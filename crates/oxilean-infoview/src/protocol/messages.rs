//! The messages, and their encoding as JSON lines.

use super::snapshot::Snapshot;
use super::types::{Diagnostic, Position};
use serde::{Deserialize, Serialize};
use std::fmt;

/// The version of the protocol. It changes only with a breaking change (see "Compatibility" in
/// `PROTOCOL.md`): additions that an older receiver can ignore keep it. A server and a client
/// with different versions do not talk: the server answers a `Ready` of another version with an
/// `Error`, and a client shows a `Connected` of another version as an error and nothing else.
pub const PROTOCOL_VERSION: u32 = 1;

/// The longest line a reader accepts (64 MiB); a longer one is an error, not an allocation.
pub const MAX_LINE_BYTES: usize = 64 * 1024 * 1024;

/// The secret of a server's TCP endpoint: 32 random bytes as 64 hexadecimal digits, written
/// only into the server's discovery record (mode 0600, see "Discovery" in `PROTOCOL.md`). A
/// client on TCP presents it in `ready`; a Unix socket (mode 0600 in a 0700 directory) needs
/// none. Its `Debug` form never shows the value, so logs cannot leak it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
#[non_exhaustive]
pub struct Secret(String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

impl Secret {
    /// The number of random bytes of a secret.
    pub const BYTES: usize = 32;

    /// A secret with this value (as read from a record).
    pub fn from_value(value: String) -> Self {
        Self(value)
    }

    /// The value (to send it in `ready`; never to log it).
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Whether `presented` is this secret. The comparison takes the same time wherever the first
    /// difference lies.
    pub fn matches(&self, presented: &Secret) -> bool {
        let (a, b) = (self.0.as_bytes(), presented.0.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }

    /// A new secret from the operating system's random source.
    #[cfg(feature = "transport")]
    pub fn generate() -> std::io::Result<Self> {
        let mut bytes = [0u8; Self::BYTES];
        getrandom::fill(&mut bytes).map_err(|e| {
            std::io::Error::other(format!(
                "no random bytes for the side channel's secret: {e}"
            ))
        })?;
        Ok(Self(bytes.iter().map(|b| format!("{b:02x}")).collect()))
    }
}

/// Who produces the snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Mode {
    /// `oxilean-tui FILE`: the infoview elaborates the file itself.
    Standalone,
    /// The side channel of `oxilean lsp`: the language server follows the editor.
    Lsp,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// The program on the server side.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ServerInfo {
    /// Its name (`oxilean-lsp`, `oxilean-tui`).
    pub name: String,
    /// Its version.
    pub version: String,
}

impl ServerInfo {
    /// The program `name` at `version`.
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
        }
    }
}

/// Which running server process this is: its process id and its start time. The discovery
/// record names the same pair, so a client can tell its server from another program that took
/// over the recorded endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ServerInstance {
    /// The process id.
    pub pid: u32,
    /// The start time in milliseconds since the Unix epoch.
    pub started_at_ms: u64,
}

impl ServerInstance {
    /// The process `pid`, started at `started_at_ms` (milliseconds since the Unix epoch).
    pub fn new(pid: u32, started_at_ms: u64) -> Self {
        Self { pid, started_at_ms }
    }
}

#[cfg(feature = "transport")]
impl ServerInstance {
    /// The instance of this process, started now (reads the system clock: not for
    /// `wasm32-unknown-unknown`, hence behind the `transport` feature).
    pub fn current() -> Self {
        let started_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        Self {
            pid: std::process::id(),
            started_at_ms,
        }
    }
}

/// Where a cursor position came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CursorSource {
    /// The editor reported a cursor move (`oxilean/cursorMoved`).
    Editor,
    /// The position of an editor request (hover, completion, code action, highlight).
    EditorRequest,
    /// A key press in the infoview.
    Keyboard,
    /// A mouse click in the infoview.
    Mouse,
    /// The command line (`--line` / `--col`).
    CommandLine,
    /// A cursor file the infoview watches.
    CursorFile,
    /// A client's `SetCursor`.
    Client,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// A message from the server to a client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ServerMessage {
    /// The first message on every connection, sent at once on accept.
    Connected {
        /// [`PROTOCOL_VERSION`] of the server.
        protocol_version: u32,
        /// The server program.
        server: ServerInfo,
        /// The file in focus, if any.
        file_uri: Option<String>,
        /// The editor the server follows, when known (`vscode`, `neovim`).
        editor: Option<String>,
        /// Who produces the snapshots.
        mode: Mode,
        /// The server process (absent for a server without a discovery record, such as the
        /// standalone TUI's own hub). Added in 0.1.7 without a version change: like every field
        /// added later, it is left out when empty (see "Compatibility" in `PROTOCOL.md`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instance: Option<ServerInstance>,
        /// The workspace folders the editor named in `initialize` (file URIs; absent when the
        /// editor named none, or for a standalone server).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        workspace_folders: Vec<String>,
    },
    /// The cursor moved.
    Cursor {
        /// The file.
        uri: String,
        /// The position.
        position: Position,
        /// Where the position came from.
        source: CursorSource,
    },
    /// What the infoview shows for the cursor.
    Snapshot(Box<Snapshot>),
    /// The diagnostics of a file (all of them, replacing the previous set).
    Diagnostics {
        /// The file.
        uri: String,
        /// The elaboration they come from (see [`Snapshot::generation`]).
        generation: u64,
        /// The diagnostics.
        items: Vec<Diagnostic>,
    },
    /// Something went wrong on the server side (the file is unreadable, a request was malformed,
    /// the protocol versions differ). The previous snapshot stays valid.
    Error {
        /// What went wrong.
        message: String,
    },
    /// The editor focused another file.
    FileFocused {
        /// The file.
        uri: String,
    },
    /// The editor closed a file. When it is the file in focus, its cursor, snapshot and
    /// diagnostics are no longer valid: a client stops showing them, and a later `Ready` does
    /// not replay them.
    FileClosed {
        /// The file.
        uri: String,
    },
}

/// A message from a client to the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ClientMessage {
    /// The client is ready: the server answers with the last cursor and the last snapshot.
    Ready {
        /// [`PROTOCOL_VERSION`] of the client (optional; when present and different, the server
        /// answers with an `Error`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol_version: Option<u32>,
        /// The client program, for logs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client: Option<String>,
        /// The secret of the server's discovery record. Required on a TCP endpoint: without it
        /// (or with another value) the server answers one `Error` and closes the connection.
        /// Ignored on a Unix socket.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        secret: Option<Secret>,
    },
    /// Ask the editor to show this position (goto).
    Navigate {
        /// The file.
        uri: String,
        /// The position.
        position: Position,
    },
    /// Move the cursor the snapshots are made for.
    SetCursor {
        /// The file.
        uri: String,
        /// The position.
        position: Position,
    },
}

/// A line that is not a message.
#[derive(Debug)]
#[non_exhaustive]
pub struct DecodeError {
    /// The JSON error.
    pub error: serde_json::Error,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "malformed protocol line: {}", self.error)
    }
}

impl std::error::Error for DecodeError {}

/// Encodes `message` as one JSON line (with the final `'\n'`).
pub fn encode_line<T: Serialize>(message: &T) -> Result<String, serde_json::Error> {
    let mut line = serde_json::to_string(message)?;
    line.push('\n');
    Ok(line)
}

/// Decodes one JSON line (a final `'\n'` / `"\r\n"` is ignored).
pub fn decode_line<'a, T: Deserialize<'a>>(line: &'a str) -> Result<T, DecodeError> {
    let trimmed = line.trim_end_matches(['\n', '\r']);
    serde_json::from_str(trimmed).map_err(|error| DecodeError { error })
}

impl ServerMessage {
    /// The value of the `type` field.
    pub fn type_name(&self) -> &'static str {
        match self {
            ServerMessage::Connected { .. } => "connected",
            ServerMessage::Cursor { .. } => "cursor",
            ServerMessage::Snapshot(_) => "snapshot",
            ServerMessage::Diagnostics { .. } => "diagnostics",
            ServerMessage::Error { .. } => "error",
            ServerMessage::FileFocused { .. } => "file_focused",
            ServerMessage::FileClosed { .. } => "file_closed",
        }
    }
}

impl ClientMessage {
    /// The value of the `type` field.
    pub fn type_name(&self) -> &'static str {
        match self {
            ClientMessage::Ready { .. } => "ready",
            ClientMessage::Navigate { .. } => "navigate",
            ClientMessage::SetCursor { .. } => "set_cursor",
        }
    }
}
