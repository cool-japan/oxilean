//! One stream connection (TCP or Unix socket): JSON lines in both directions, one reader and one
//! writer thread per connection.

use super::hub::{Hub, Trust};
use crate::protocol::compat::{decode_client_line, Decoded};
use crate::protocol::{encode_line, ServerMessage, MAX_LINE_BYTES, PROTOCOL_VERSION};
use std::collections::BTreeSet;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;

/// A byte stream the transports run on.
pub trait Conn: Read + Write + Send + 'static {
    /// A second handle to the same stream.
    fn try_clone_conn(&self) -> io::Result<Self>
    where
        Self: Sized;
    /// Shuts both directions down (wakes a reader blocked on it).
    fn shutdown_conn(&self);
}

impl Conn for std::net::TcpStream {
    fn try_clone_conn(&self) -> io::Result<Self> {
        self.try_clone()
    }
    fn shutdown_conn(&self) {
        // Already closed by the peer: nothing to do.
        let _ = self.shutdown(std::net::Shutdown::Both);
    }
}

#[cfg(unix)]
impl Conn for std::os::unix::net::UnixStream {
    fn try_clone_conn(&self) -> io::Result<Self> {
        self.try_clone()
    }
    fn shutdown_conn(&self) {
        // Already closed by the peer: nothing to do.
        let _ = self.shutdown(std::net::Shutdown::Both);
    }
}

/// Reads one line (without its `'\n'`) into `buf`. `Ok(false)` at the end of the stream with
/// nothing read. A line longer than `max` bytes is an `InvalidData` error.
pub fn read_line_limited<R: BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max: usize,
) -> io::Result<bool> {
    buf.clear();
    loop {
        let available = match reader.fill_buf() {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if available.is_empty() {
            return Ok(!buf.is_empty());
        }
        let (chunk, done) = match available.iter().position(|&b| b == b'\n') {
            Some(i) => (&available[..i], Some(i + 1)),
            None => (available, None),
        };
        if buf.len() + chunk.len() > max {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("protocol line longer than {max} bytes"),
            ));
        }
        buf.extend_from_slice(chunk);
        let used = done.unwrap_or(available.len());
        reader.consume(used);
        if done.is_some() {
            return Ok(true);
        }
    }
}

/// The open connections of a server, to shut them down with it.
pub struct Connections<S: Conn> {
    streams: Mutex<Vec<(u64, S)>>,
}

impl<S: Conn> Default for Connections<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Conn> Connections<S> {
    /// An empty set.
    pub fn new() -> Self {
        Self {
            streams: Mutex::new(Vec::new()),
        }
    }
    fn add(&self, id: u64, stream: S) {
        self.streams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, stream));
    }
    fn remove(&self, id: u64) {
        self.streams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(i, _)| *i != id);
    }
    /// Shuts every connection down.
    pub fn shutdown_all(&self) {
        let streams = std::mem::take(&mut *self.streams.lock().unwrap_or_else(|e| e.into_inner()));
        for (_, s) in &streams {
            s.shutdown_conn();
        }
    }
}

/// Serves one accepted connection on `hub` as a client with `trust` (see [`Hub`]): `Connected`
/// and every broadcast go out, client lines come in. Returns at once; two threads run the
/// connection until either side closes it. When the client's queue ends (it overflowed, the
/// client was refused or unregistered), the writer closes the connection.
pub fn serve<S: Conn>(
    hub: &Hub,
    stream: S,
    connections: &Arc<Connections<S>>,
    trust: Trust,
) -> io::Result<()> {
    let reader = stream.try_clone_conn()?;
    let mut writer = stream.try_clone_conn()?;
    let (id, queue) = hub.register_as(trust);
    connections.add(id, stream);
    let writer_hub = hub.clone();
    thread::Builder::new()
        .name(format!("infoview-writer-{id}"))
        .spawn(move || {
            while let Some(message) = queue.pop() {
                let ok = encode_line(&*message)
                    .map_err(io::Error::other)
                    .and_then(|line| writer.write_all(line.as_bytes()))
                    .and_then(|()| writer.flush());
                if ok.is_err() {
                    break;
                }
            }
            writer_hub.unregister(id);
            writer.shutdown_conn();
        })?;
    let reader_hub = hub.clone();
    let reader_connections = Arc::clone(connections);
    thread::Builder::new()
        .name(format!("infoview-reader-{id}"))
        .spawn(move || {
            let mut reader = BufReader::new(reader);
            let mut buf = Vec::new();
            // Unknown client message types already answered on this connection (each is named
            // once; the connection stays).
            let mut named: BTreeSet<String> = BTreeSet::new();
            while let Ok(true) = read_line_limited(&mut reader, &mut buf, MAX_LINE_BYTES) {
                let text = String::from_utf8_lossy(&buf);
                if text.trim().is_empty() {
                    continue;
                }
                match decode_client_line(&text) {
                    // Unknown fields of a known message are ignored by the rule.
                    Decoded::Message { message, .. } => reader_hub.handle(id, message),
                    // A pending (TCP) client that sends anything but `ready` is refused.
                    Decoded::UnknownType(_) | Decoded::Malformed(_)
                        if reader_hub.refuse_if_pending(id) => {}
                    Decoded::UnknownType(t) => {
                        if named.insert(t.clone()) {
                            reader_hub.send_to(id, unknown_client_type(&t));
                        }
                    }
                    Decoded::Malformed(e) => reader_hub.send_to(
                        id,
                        ServerMessage::Error {
                            message: e.to_string(),
                        },
                    ),
                }
            }
            reader_hub.unregister(id);
            reader_connections.remove(id);
        })?;
    Ok(())
}

/// The `error` a server answers an unknown client message type with (once per type and
/// connection; the message is ignored and the connection stays).
pub fn unknown_client_type(type_name: &str) -> ServerMessage {
    ServerMessage::Error {
        message: format!(
            "this server (protocol {PROTOCOL_VERSION}) does not know the client message `{type_name}`; it was ignored"
        ),
    }
}
