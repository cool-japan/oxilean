//! The client side: a stream client (TCP or Unix socket) and the in-process client, behind one
//! trait.

use super::conn::{read_line_limited, Conn};
use super::discovery::{DiscoveryRecord, Endpoint};
use super::hub::{ClientId, Hub};
use super::probe::{live_servers, ProbeOptions};
use super::queue::ClientQueue;
#[cfg(any(test, feature = "planted-faults"))]
use crate::protocol::compat::DecodeFault;
use crate::protocol::compat::{decode_rule, Decoded, Unknown};
use crate::protocol::{encode_line, ClientMessage, Secret, ServerMessage, MAX_LINE_BYTES};
use std::io::{self, BufReader};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// What a client receives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientEvent {
    /// A message from the server.
    Message(ServerMessage),
    /// A line that is not a message (the decoding error).
    Malformed(String),
    /// Something in the last message (or a whole message) that this version does not know,
    /// sent by a newer server: ignored by the compatibility rule (see
    /// [`crate::protocol::compat`]). It follows the message it was found in.
    Unknown(Unknown),
    /// The server closed the connection (or it broke).
    Disconnected,
}

/// A connection to an infoview server.
pub trait InfoviewClient {
    /// Sends a message to the server.
    fn send(&mut self, message: &ClientMessage) -> io::Result<()>;
    /// The next event, waiting at most `timeout`.
    fn recv_timeout(&self, timeout: Duration) -> Result<ClientEvent, RecvTimeoutError>;
    /// The next event, if one is waiting.
    fn try_recv(&self) -> Result<ClientEvent, TryRecvError>;
}

/// A client over a stream (TCP or Unix socket); a reader thread turns lines into events.
///
/// A client that knows the server's secret (from its discovery record) puts it into every
/// `ready` it sends, so that a TCP endpoint serves it; the application's messages need not
/// carry it.
pub struct StreamClient {
    writer: Box<dyn ConnWriter>,
    events: Receiver<ClientEvent>,
    secret: Option<Secret>,
}

/// The writing half of a stream, object-safe.
trait ConnWriter: Send {
    fn write_line(&mut self, line: &str) -> io::Result<()>;
    fn shutdown(&self);
}

struct Writer<S: Conn>(S);

impl<S: Conn> ConnWriter for Writer<S> {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.0.write_all(line.as_bytes())?;
        self.0.flush()
    }
    fn shutdown(&self) {
        self.0.shutdown_conn();
    }
}

/// How a stream client decodes (a planted fault for the protocol gate; the default is the
/// production behaviour), and the secret it presents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientOptions {
    /// A planted fault of the decoder (feature `planted-faults`).
    #[cfg(any(test, feature = "planted-faults"))]
    pub fault: Option<DecodeFault>,
    /// The secret of the server's discovery record, put into every `ready` (required on TCP).
    pub secret: Option<Secret>,
}

impl ClientOptions {
    /// The production options presenting `secret` (no planted fault).
    pub fn with_secret(secret: Option<Secret>) -> Self {
        Self {
            #[cfg(any(test, feature = "planted-faults"))]
            fault: None,
            secret,
        }
    }
}

/// The events of one line by the compatibility rule: the message, then what in it is unknown;
/// an unknown message type alone; a malformed line (with the planted fault, an unknown type is
/// malformed too and ends the connection).
fn line_events(text: &str, unknown_type_fatal: bool) -> (Vec<ClientEvent>, bool) {
    match decode_rule::<ServerMessage>(text, unknown_type_fatal) {
        Decoded::Message { message, unknown } => {
            let mut events = vec![ClientEvent::Message(message)];
            events.extend(unknown.into_iter().map(ClientEvent::Unknown));
            (events, false)
        }
        Decoded::UnknownType(t) => (vec![ClientEvent::Unknown(Unknown::MessageType(t))], false),
        Decoded::Malformed(e) => (
            vec![ClientEvent::Malformed(e.to_string())],
            unknown_type_fatal,
        ),
    }
}

impl StreamClient {
    fn start<S: Conn>(stream: S, options: ClientOptions) -> io::Result<Self> {
        let secret = options.secret.clone();
        #[cfg(any(test, feature = "planted-faults"))]
        let unknown_type_fatal = options.fault == Some(DecodeFault::UnknownTypeFatal);
        #[cfg(not(any(test, feature = "planted-faults")))]
        let unknown_type_fatal = false;
        let reader = stream.try_clone_conn()?;
        let (tx, events) = mpsc::channel();
        thread::Builder::new()
            .name("infoview-client-reader".to_string())
            .spawn(move || {
                let mut reader = BufReader::new(reader);
                let mut buf = Vec::new();
                loop {
                    let (batch, fatal) =
                        match read_line_limited(&mut reader, &mut buf, MAX_LINE_BYTES) {
                            Ok(true) => {
                                let text = String::from_utf8_lossy(&buf);
                                if text.trim().is_empty() {
                                    continue;
                                }
                                line_events(&text, unknown_type_fatal)
                            }
                            Ok(false) | Err(_) => (Vec::new(), true),
                        };
                    for event in batch {
                        if tx.send(event).is_err() {
                            return;
                        }
                    }
                    if fatal {
                        // The receiver may be gone already: nothing to tell.
                        let _ = tx.send(ClientEvent::Disconnected);
                        return;
                    }
                }
            })?;
        Ok(Self {
            writer: Box::new(Writer(stream)),
            events,
            secret,
        })
    }

    /// Connects to TCP `127.0.0.1:port`, presenting `secret` (the one of the server's
    /// discovery record) in `ready`.
    pub fn connect_tcp(port: u16, secret: Option<Secret>) -> io::Result<Self> {
        Self::connect_tcp_with(port, ClientOptions::with_secret(secret))
    }

    fn connect_tcp_with(port: u16, options: ClientOptions) -> io::Result<Self> {
        let stream = std::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))?;
        stream.set_nodelay(true)?;
        Self::start(stream, options)
    }

    /// Connects to the Unix domain socket `path`.
    #[cfg(unix)]
    pub fn connect_unix(path: &Path) -> io::Result<Self> {
        Self::start(
            std::os::unix::net::UnixStream::connect(path)?,
            ClientOptions::default(),
        )
    }

    /// Connects to `endpoint` without a secret (a Unix socket, or a probe that only waits for
    /// `connected`; a TCP endpoint refuses its `ready`).
    pub fn connect(endpoint: &Endpoint) -> io::Result<Self> {
        Self::connect_with(endpoint, ClientOptions::default())
    }

    /// Connects to the server of `record`: its endpoint, presenting its secret.
    pub fn connect_record(record: &DiscoveryRecord) -> io::Result<Self> {
        Self::connect_with(
            &record.endpoint,
            ClientOptions::with_secret(record.secret.clone()),
        )
    }

    /// Connects to `endpoint` with `options`.
    pub fn connect_with(endpoint: &Endpoint, options: ClientOptions) -> io::Result<Self> {
        match endpoint {
            Endpoint::Tcp { host, port } => {
                let local = host
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback());
                if !local {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("refusing a non-loopback infoview endpoint {host}"),
                    ));
                }
                Self::connect_tcp_with(*port, options)
            }
            #[cfg(unix)]
            Endpoint::Unix { path } => {
                Self::start(std::os::unix::net::UnixStream::connect(path)?, options)
            }
            #[cfg(not(unix))]
            Endpoint::Unix { path } => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "{}: Unix sockets are not available on this platform",
                    path.display()
                ),
            )),
            Endpoint::Unknown => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "an endpoint of a kind this version does not know",
            )),
        }
    }

    /// Connects to the only live server recorded in `dir` (see
    /// [`super::discovery`] and [`super::probe`]): an error when there is none, or more than
    /// one (then a choice is needed; `oxilean-tui --attach` has the rules).
    pub fn connect_discovered(dir: &Path) -> io::Result<Self> {
        Self::connect_discovered_with(dir, &ProbeOptions::default())
    }

    /// [`StreamClient::connect_discovered`] with other checks of the records (a shorter wait in
    /// tests).
    pub fn connect_discovered_with(dir: &Path, probe: &ProbeOptions) -> io::Result<Self> {
        let live = live_servers(dir, probe)?;
        match live.as_slice() {
            [one] => match &one.record {
                Some(r) => Self::connect_record(r),
                None => Err(io::Error::other("a live server without a record")),
            },
            [] => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "no infoview server found in {}; start `oxilean lsp` (with the same discovery directory) first, or run `oxilean-tui FILE` standalone",
                    dir.display()
                ),
            )),
            several => Err(io::Error::other(format!(
                "{} live infoview servers in {} (pids {}); choose one",
                several.len(),
                dir.display(),
                several
                    .iter()
                    .map(|e| e.pid.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// Closes the connection (dropping the client does the same).
    pub fn close(self) {
        drop(self);
    }
}

impl Drop for StreamClient {
    fn drop(&mut self) {
        // The reader thread holds a second handle to the stream: shut the stream down so that
        // it ends and the server sees the client go.
        self.writer.shutdown();
    }
}

impl InfoviewClient for StreamClient {
    fn send(&mut self, message: &ClientMessage) -> io::Result<()> {
        let line = match (message, &self.secret) {
            (
                ClientMessage::Ready {
                    protocol_version,
                    client,
                    secret: None,
                },
                Some(own),
            ) => encode_line(&ClientMessage::Ready {
                protocol_version: *protocol_version,
                client: client.clone(),
                secret: Some(own.clone()),
            }),
            _ => encode_line(message),
        }
        .map_err(io::Error::other)?;
        self.writer.write_line(&line)
    }
    fn recv_timeout(&self, timeout: Duration) -> Result<ClientEvent, RecvTimeoutError> {
        self.events.recv_timeout(timeout)
    }
    fn try_recv(&self) -> Result<ClientEvent, TryRecvError> {
        self.events.try_recv()
    }
}

/// A client in the same process (the TUI's standalone mode): typed messages, no encoding.
pub struct InProcessClient {
    hub: Hub,
    id: ClientId,
    queue: Arc<ClientQueue>,
}

impl InProcessClient {
    /// Connects to `hub`: like a stream client, the first message is `Connected`.
    pub fn connect(hub: &Hub) -> Self {
        let (id, queue) = hub.register();
        Self {
            hub: hub.clone(),
            id,
            queue,
        }
    }

    /// The client's id at the hub.
    pub fn id(&self) -> ClientId {
        self.id
    }

    fn event(message: Arc<ServerMessage>) -> ClientEvent {
        ClientEvent::Message(Arc::unwrap_or_clone(message))
    }
}

impl InfoviewClient for InProcessClient {
    fn send(&mut self, message: &ClientMessage) -> io::Result<()> {
        self.hub.handle(self.id, message.clone());
        Ok(())
    }
    fn recv_timeout(&self, timeout: Duration) -> Result<ClientEvent, RecvTimeoutError> {
        match self.queue.pop_timeout(timeout) {
            Ok(Some(m)) => Ok(Self::event(m)),
            Ok(None) => Ok(ClientEvent::Disconnected),
            Err(e) => Err(e),
        }
    }
    fn try_recv(&self) -> Result<ClientEvent, TryRecvError> {
        match self.queue.try_pop() {
            Ok(Some(m)) => Ok(Self::event(m)),
            Ok(None) => Ok(ClientEvent::Disconnected),
            Err(e) => Err(e),
        }
    }
}

impl Drop for InProcessClient {
    fn drop(&mut self) {
        self.hub.unregister(self.id);
    }
}
