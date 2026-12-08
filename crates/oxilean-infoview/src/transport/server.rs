//! The listeners: TCP on 127.0.0.1, and a Unix domain socket on Unix. Each accepts any number
//! of clients and serves them on a [`Hub`].
//!
//! A client on the Unix socket is trusted (the socket has mode 0600 in a 0700 directory: only
//! the user can connect). TCP on the loopback interface is open to every local account, so a
//! client on TCP is pending until it presents the hub's secret in `ready` (see [`Hub`]); the
//! secret goes into the discovery record, which only the user can read. A server falls back to
//! TCP only when the socket cannot be used ([`Listener::fallback`] says why), and says so.

use super::conn::{serve, Conn, Connections};
use super::discovery::{self, DiscoveryRecord, Endpoint};
use super::hub::{Hub, Trust};
use crate::protocol::{Secret, ServerInstance};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// How long the accept loop sleeps when no client is waiting.
const ACCEPT_POLL: Duration = Duration::from_millis(20);

/// A listener whose accept loop runs on its own thread.
pub struct Listener {
    endpoint: Endpoint,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    shutdown_conns: Box<dyn Fn() + Send>,
    socket_file: Option<PathBuf>,
    discovery: Option<(PathBuf, ServerInstance)>,
    secret: Option<Secret>,
    fallback: Option<String>,
}

impl Listener {
    /// Where it listens.
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Why this listener is on TCP although the platform's choice is the Unix socket (the
    /// socket path is too long, binding failed, or the platform has no Unix sockets); `None`
    /// when it is on the Unix socket, or on TCP because it was asked for.
    pub fn fallback(&self) -> Option<&str> {
        self.fallback.as_deref()
    }

    /// The secret a client presents on this endpoint (`Some` on TCP only).
    pub fn secret(&self) -> Option<&Secret> {
        self.secret.as_ref()
    }

    /// Writes the server's record (with this listener's endpoint) to its file in `dir` (see
    /// [`discovery`]); the file is removed again when the listener stops, if it still names
    /// the record's process and start time. Publishing again rewrites the record (a server
    /// publishes once it knows its workspace folders).
    pub fn publish(&mut self, dir: &Path, record: &DiscoveryRecord) -> io::Result<PathBuf> {
        let record = DiscoveryRecord {
            endpoint: self.endpoint.clone(),
            secret: self.secret.clone(),
            ..record.clone()
        };
        let path = discovery::write_record(dir, &record)?;
        self.discovery = Some((dir.to_path_buf(), record.instance()));
        Ok(path)
    }

    /// Stops accepting, closes every connection, removes the socket file and the discovery
    /// file.
    pub fn shutdown(mut self) {
        self.stop_now();
    }

    fn stop_now(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            // The accept thread only ends; a panic there has nothing left to clean up.
            let _ = t.join();
        }
        (self.shutdown_conns)();
        if let Some(path) = self.socket_file.take() {
            // Already gone: nothing to do.
            let _ = std::fs::remove_file(path);
        }
        if let Some((dir, instance)) = self.discovery.take() {
            // A file that names another instance stays; an error leaves a stale record that
            // clients skip and the next starting server removes.
            let _ = discovery::remove_record_if_ours(&dir, instance);
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop_now();
    }
}

fn accept_loop<S: Conn, L: Send + 'static>(
    hub: Hub,
    listener: L,
    accept: impl Fn(&L) -> io::Result<S> + Send + 'static,
    stop: Arc<AtomicBool>,
    connections: Arc<Connections<S>>,
    trust: Trust,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("infoview-accept".to_string())
        .spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match accept(&listener) {
                    Ok(stream) => {
                        // A connection whose threads cannot start is dropped (closed).
                        let _ = serve(&hub, stream, &connections, trust);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(ACCEPT_POLL),
                    Err(_) => thread::sleep(ACCEPT_POLL),
                }
            }
        })
}

/// Listens on TCP `127.0.0.1:port` (`0` picks a free port) and serves every client on `hub`
/// as a pending client: it must present the hub's secret ([`Hub::ensure_secret`], made here
/// if the hub has none) in `ready`.
pub fn listen_tcp(hub: &Hub, port: u16) -> io::Result<Listener> {
    let secret = hub.ensure_secret()?;
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
    listener.set_nonblocking(true)?;
    let local = listener.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let connections: Arc<Connections<TcpStream>> = Arc::new(Connections::new());
    let thread = accept_loop(
        hub.clone(),
        listener,
        |l: &TcpListener| {
            let (stream, peer) = l.accept()?;
            if !peer.ip().is_loopback() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "not a loopback peer",
                ));
            }
            stream.set_nonblocking(false)?;
            stream.set_nodelay(true)?;
            Ok(stream)
        },
        stop.clone(),
        connections.clone(),
        Trust::Pending,
    )?;
    Ok(Listener {
        endpoint: Endpoint::Tcp {
            host: Ipv4Addr::LOCALHOST.to_string(),
            port: local.port(),
        },
        stop,
        thread: Some(thread),
        shutdown_conns: Box::new(move || connections.shutdown_all()),
        socket_file: None,
        discovery: None,
        secret: Some(secret),
        fallback: None,
    })
}

/// Listens on the Unix domain socket `path` (a stale socket file there is replaced; the socket
/// gets mode 0600) and serves every client on `hub`.
#[cfg(unix)]
pub fn listen_unix(hub: &Hub, path: &Path) -> io::Result<Listener> {
    use std::os::unix::net::{UnixListener, UnixStream};
    if path.as_os_str().len() > discovery::max_socket_path_len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "socket path {} is longer than {} bytes",
                path.display(),
                discovery::max_socket_path_len()
            ),
        ));
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        discovery::ensure_private_dir(dir)?;
    }
    if path.exists() {
        // A socket nobody listens on any more (a server that was killed).
        match UnixStream::connect(path) {
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    format!("{} is in use by a running server", path.display()),
                ))
            }
            Err(_) => std::fs::remove_file(path)?,
        }
    }
    let listener = UnixListener::bind(path)?;
    discovery::make_private_file(path)?;
    listener.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let connections: Arc<Connections<UnixStream>> = Arc::new(Connections::new());
    let thread = accept_loop(
        hub.clone(),
        listener,
        |l: &UnixListener| {
            let (stream, _) = l.accept()?;
            stream.set_nonblocking(false)?;
            Ok(stream)
        },
        stop.clone(),
        connections.clone(),
        Trust::Trusted,
    )?;
    Ok(Listener {
        endpoint: Endpoint::Unix {
            path: path.to_path_buf(),
        },
        stop,
        thread: Some(thread),
        shutdown_conns: Box::new(move || connections.shutdown_all()),
        socket_file: Some(path.to_path_buf()),
        discovery: None,
        secret: None,
        fallback: None,
    })
}

/// Listens on the platform's preferred transport for the discovery directory `dir`: the Unix
/// socket `infoview-<pid>.sock` in `dir` on Unix (TCP when the path is too long or binding
/// fails), TCP on a free loopback port elsewhere. A TCP listener here names why in
/// [`Listener::fallback`], so that the server can tell the user. Nothing is published yet
/// ([`Listener::publish`]). A directory that is not private is refused first (no fallback): the
/// record that holds the TCP secret could not be written there either.
pub fn listen_in(hub: &Hub, dir: &Path) -> io::Result<Listener> {
    discovery::ensure_private_dir(dir)?;
    #[cfg(unix)]
    let listener =
        match discovery::socket_path(dir, std::process::id()).and_then(|p| listen_unix(hub, &p)) {
            Ok(l) => l,
            Err(e) => {
                let mut l = listen_tcp(hub, 0)?;
                l.fallback = Some(format!("the Unix socket could not be used: {e}"));
                l
            }
        };
    #[cfg(not(unix))]
    let listener = {
        let mut l = listen_tcp(hub, 0)?;
        l.fallback = Some("this platform has no Unix domain sockets".to_string());
        l
    };
    Ok(listener)
}

/// [`listen_in`], then publishes `record` (with the real endpoint) in `dir`.
pub fn listen_and_publish(hub: &Hub, dir: &Path, record: &DiscoveryRecord) -> io::Result<Listener> {
    let mut listener = listen_in(hub, dir)?;
    listener.publish(dir, record)?;
    Ok(listener)
}
