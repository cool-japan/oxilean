//! The side channel of `oxilean lsp`: the infoview protocol (crate `oxilean-infoview`) served
//! next to the language server, so that `oxilean-tui --attach` follows the editor.
//!
//! - A listener (the protocol crate's transport: a Unix socket on Unix, TCP on 127.0.0.1
//!   elsewhere) starts with the server. A client on TCP must present the secret of the
//!   discovery record (mode 0600) in `ready`. When the server falls back to TCP on Unix (the
//!   socket path is too long, binding failed) it says so: on stderr at once, and to the user
//!   by `window/showMessage` after `initialize` ([`SideChannel::fallback_notice`]). After `initialize` the server writes its own discovery
//!   record (`oxilean_infoview::transport::discovery`: one file per server, named after its
//!   process id, with its workspace folders, endpoint and start time); the record goes when the
//!   server ends. Several servers (one per editor window) live side by side; `oxilean-tui`
//!   chooses among them. A starting server also removes the records of servers proven gone
//!   (`sweep_stale`, in a thread of its own: it never delays the language server).
//! - Every client gets `connected` at once (the hub sends it); then the server broadcasts, for
//!   the file in focus: `file_focused` when the focus changes, `cursor` and `snapshot` on every
//!   cursor event, `diagnostics` and `snapshot` on every re-elaboration.
//! - A client's `navigate` of a `file:` URI of an open document or of a file inside a
//!   workspace folder becomes a `window/showDocument` request to the editor (any other URI is
//!   refused with an `error`: `crate::lsp::server::show_document`); a client's
//!   `set_cursor` moves the cursor the snapshots are made for. Both arrive on the language
//!   server's own thread through its event channel, so nothing here blocks the stdio loop:
//!   broadcasting only puts messages on the clients' queues.

use super::bridge::info_position;
use crate::lsp::Position;
use crate::lsp::SERVER_NAME;
use crate::lsp::SERVER_VERSION;
use oxilean_infoview::protocol::ServerMessage;
use oxilean_infoview::protocol::{
    CursorSource, Mode, Position as InfoPosition, ServerInfo, ServerInstance,
};
use oxilean_infoview::session::FileSession;
#[cfg(test)]
use oxilean_infoview::transport::TransportFault;
use oxilean_infoview::transport::{
    default_dir, listen_in, sweep_stale, DiscoveryRecord, Endpoint, Hub, HubConfig, Incoming,
    Listener, ProbeOptions,
};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

/// How the side channel starts.
#[derive(Clone, Debug, Default)]
pub struct SideChannelOptions {
    /// Whether to start it at all.
    pub enabled: bool,
    /// The discovery directory (`None`: the protocol crate's per-user default,
    /// `$OXILEAN_INFOVIEW_DIR` first).
    pub dir: Option<PathBuf>,
    /// A planted fault of the transport (gate tests only; exists in test builds only).
    #[cfg(test)]
    pub fault: Option<TransportFault>,
    /// Planted fault (gate tests only; exists in test builds only): a change of the focused
    /// file is not announced with `file_focused`.
    #[cfg(test)]
    pub no_file_focused: bool,
}

impl SideChannelOptions {
    /// The side channel on, in the default discovery directory.
    pub fn on() -> Self {
        Self {
            enabled: true,
            dir: None,
            #[cfg(test)]
            fault: None,
            #[cfg(test)]
            no_file_focused: false,
        }
    }
}

/// The running side channel: its hub, its listener, and what it last told the clients.
pub struct SideChannel {
    hub: Hub,
    listener: Option<Listener>,
    dir: PathBuf,
    instance: ServerInstance,
    record: Option<PathBuf>,
    focus: Option<String>,
    cursor: Option<(String, Position)>,
    last_snapshot: Option<(String, Position, u64)>,
    #[cfg(test)]
    no_file_focused: bool,
}

/// How an endpoint is named in the log and to the user: its kind and address.
pub fn endpoint_kind(endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Unix { path } => format!("Unix socket {}", path.display()),
        Endpoint::Tcp { host, port } => {
            format!("TCP {host}:{port} (clients present the secret of the discovery record)")
        }
        Endpoint::Unknown => "an endpoint of an unknown kind".to_string(),
    }
}

/// The side channel's description of this server.
pub fn server_info() -> ServerInfo {
    ServerInfo::new(SERVER_NAME.to_string(), SERVER_VERSION.to_string())
}

impl SideChannel {
    /// The planted fault `no_file_focused` (test builds only).
    #[cfg(test)]
    fn planted_no_file_focused(&self) -> bool {
        self.no_file_focused
    }

    /// The planted fault `no_file_focused`: never on in the program.
    #[cfg(not(test))]
    fn planted_no_file_focused(&self) -> bool {
        false
    }
}

impl SideChannel {
    /// Starts the listener and publishes its endpoint. Returns the side channel and the
    /// receiver of the clients' `navigate` / `set_cursor` messages.
    pub fn start(options: &SideChannelOptions) -> io::Result<(SideChannel, Receiver<Incoming>)> {
        let instance = ServerInstance::current();
        let mut config = HubConfig::new(server_info(), Mode::Lsp);
        #[cfg(test)]
        {
            config.fault = options.fault;
        }
        config.instance = Some(instance);
        let (hub, incoming) = Hub::new(config);
        let dir = match options.dir.clone().or_else(default_dir) {
            Some(d) => d,
            None => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "no directory for the infoview discovery record (set OXILEAN_INFOVIEW_DIR)",
                ))
            }
        };
        let listener = listen_in(&hub, &dir)?;
        sweep_in_background(&dir);
        Ok((
            SideChannel {
                hub,
                listener: Some(listener),
                dir,
                instance,
                record: None,
                focus: None,
                cursor: None,
                last_snapshot: None,
                #[cfg(test)]
                no_file_focused: options.no_file_focused,
            },
            incoming,
        ))
    }

    /// Where it listens.
    pub fn endpoint(&self) -> Option<&Endpoint> {
        self.listener.as_ref().map(|l| l.endpoint())
    }

    /// Why it listens on TCP although the platform's choice is the Unix socket (`None` on the
    /// socket).
    pub fn fallback(&self) -> Option<&str> {
        self.listener.as_ref().and_then(|l| l.fallback())
    }

    /// The sentence that tells the user about a TCP fallback, if there is one.
    pub fn fallback_notice(&self) -> Option<String> {
        let why = self.fallback()?;
        let endpoint = self.endpoint().map(endpoint_kind).unwrap_or_default();
        Some(format!(
            "OxiLean infoview side channel: listening on {endpoint} instead of a Unix socket, because {why}. Only clients that read the secret from the discovery record ({}) are served.",
            self.dir.display()
        ))
    }

    /// The hub (for tests: client counts).
    pub fn hub(&self) -> &Hub {
        &self.hub
    }

    /// The editor's name, from the client info of `initialize`.
    pub fn set_editor(&self, editor: Option<String>) {
        self.hub.set_editor(editor);
    }

    /// This server process, as its record and `connected` name it.
    pub fn instance(&self) -> ServerInstance {
        self.instance
    }

    /// The record file, once written.
    pub fn record_path(&self) -> Option<&Path> {
        self.record.as_deref()
    }

    /// Writes (or rewrites) this server's discovery record with the editor's workspace folders
    /// (file URIs, from `initialize`); later clients get them in `connected` too.
    pub fn publish(&mut self, workspace_folders: Vec<String>) -> io::Result<PathBuf> {
        self.hub.set_workspace_folders(workspace_folders.clone());
        let listener = self.listener.as_mut().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotConnected, "the side channel stopped")
        })?;
        let record = DiscoveryRecord::new(
            server_info(),
            self.instance,
            workspace_folders,
            listener.endpoint().clone(),
        );
        let path = listener.publish(&self.dir, &record)?;
        self.record = Some(path.clone());
        Ok(path)
    }

    /// The file in focus.
    pub fn focus(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    /// The last cursor.
    pub fn cursor(&self) -> Option<&(String, Position)> {
        self.cursor.as_ref()
    }

    fn snapshot_message(session: &FileSession, position: InfoPosition) -> ServerMessage {
        ServerMessage::Snapshot(Box::new(session.snapshot(position)))
    }

    /// A cursor event: `file_focused` first when the file changes (then the file's
    /// diagnostics), then `cursor`, then the `snapshot` of `session` (the file's current
    /// elaboration, when it is open). A repeated event (same file, position and elaboration)
    /// sends nothing.
    pub fn cursor_moved(
        &mut self,
        uri: &str,
        position: Position,
        source: CursorSource,
        session: Option<&FileSession>,
    ) {
        let generation = session.map_or(0, |s| s.generation());
        if self.last_snapshot.as_ref() == Some(&(uri.to_string(), position.clone(), generation)) {
            return;
        }
        let refocused = self.focus.as_deref() != Some(uri);
        if refocused {
            self.focus = Some(uri.to_string());
            self.hub.set_file_uri(Some(uri.to_string()));
            if !self.planted_no_file_focused() {
                self.hub.broadcast(ServerMessage::FileFocused {
                    uri: uri.to_string(),
                });
            }
        }
        self.cursor = Some((uri.to_string(), position.clone()));
        self.hub.broadcast(ServerMessage::Cursor {
            uri: uri.to_string(),
            position: info_position(&position),
            source,
        });
        if let Some(session) = session {
            self.hub
                .broadcast(Self::snapshot_message(session, info_position(&position)));
            if refocused {
                self.hub.broadcast(session.diagnostics_message());
            }
            self.last_snapshot = Some((uri.to_string(), position, generation));
        }
    }

    /// A re-elaboration of `uri`: when it is the file in focus, its `diagnostics` and the
    /// `snapshot` at the last cursor.
    pub fn reelaborated(&mut self, uri: &str, session: &FileSession) {
        self.reelaborated_with(uri, session, false);
    }

    /// [`SideChannel::reelaborated`] with the planted fault `l_other_file` (gate tests only):
    /// another file's re-elaboration is broadcast as if it were the focused file.
    pub fn reelaborated_with(&mut self, uri: &str, session: &FileSession, l_other_file: bool) {
        if self.focus.as_deref() != Some(uri) && !l_other_file {
            return;
        }
        self.hub.broadcast(session.diagnostics_message());
        if let Some((cursor_uri, position)) = self.cursor.clone() {
            if cursor_uri == uri || l_other_file {
                self.hub
                    .broadcast(Self::snapshot_message(session, info_position(&position)));
                self.last_snapshot = Some((cursor_uri, position, session.generation()));
            }
        }
    }

    /// `uri` was closed: when it was in focus, the clients get a `file_closed` (they stop
    /// showing its snapshot, and the hub no longer replays it) and the focus is cleared.
    pub fn closed(&mut self, uri: &str) {
        if self.focus.as_deref() == Some(uri) {
            self.hub.broadcast(ServerMessage::FileClosed {
                uri: uri.to_string(),
            });
            self.focus = None;
            self.cursor = None;
            self.last_snapshot = None;
        }
    }

    /// Stops the listener (closes every connection, removes the discovery record).
    pub fn shutdown(&mut self) {
        if let Some(listener) = self.listener.take() {
            listener.shutdown();
        }
    }
}

/// Removes the records of servers proven gone, in a thread of its own (a check waits up to
/// `CONNECTED_WAIT` for an endpoint that accepts but does not answer).
fn sweep_in_background(dir: &Path) {
    let dir = dir.to_path_buf();
    // A failed start of the thread only leaves stale records, which clients skip anyway.
    let _ = std::thread::Builder::new()
        .name("infoview-sweep".to_string())
        .spawn(move || {
            let _ = sweep_stale(&dir, &ProbeOptions::default());
        });
}

impl Drop for SideChannel {
    fn drop(&mut self) {
        self.shutdown();
    }
}
