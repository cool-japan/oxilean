//! The server side of every transport: the hub keeps the connected clients, broadcasts the
//! server's messages to all of them, and answers their `Ready`.
//!
//! Every client has a bounded queue ([`super::queue`]): a client that stops reading keeps only
//! the latest cursor, snapshot and diagnostics, or is disconnected.
//!
//! A client is **trusted** (an in-process client, a client on the Unix socket, whose file mode
//! lets only the user connect) or **pending** (a client on TCP, which any local account can
//! reach). A pending client gets a `Connected` that names the server only (no file, editor or
//! workspace folders) and nothing else until it presents the hub's [`Secret`] in `Ready`; the
//! secret is written only into the server's discovery record (mode 0600). A `Ready` without the
//! secret, or any other message of a pending client, gets one `Error` and the connection is
//! closed; its `Navigate` and `SetCursor` never reach the application.

use super::queue::{ClientQueue, Pushed, QueueStats};
#[cfg(not(any(test, feature = "planted-faults")))]
use crate::faults::TransportFault;
#[cfg(any(test, feature = "planted-faults"))]
pub use crate::faults::TransportFault;
use crate::protocol::{
    ClientMessage, Mode, Secret, ServerInfo, ServerInstance, ServerMessage, PROTOCOL_VERSION,
};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

/// A connected client, numbered from 1 per hub.
pub type ClientId = u64;

/// What the hub tells every client in its `Connected` message (and, with the feature
/// `planted-faults`, a planted fault).
#[derive(Clone, Debug)]
pub struct HubConfig {
    /// The server program.
    pub server: ServerInfo,
    /// The file in focus.
    pub file_uri: Option<String>,
    /// The editor the server follows.
    pub editor: Option<String>,
    /// Who produces the snapshots.
    pub mode: Mode,
    /// The server process, as its discovery record names it (`None` for a hub without a
    /// record, such as the standalone TUI's).
    pub instance: Option<ServerInstance>,
    /// The workspace folders of the editor (file URIs).
    pub workspace_folders: Vec<String>,
    /// The secret a pending (TCP) client presents in `Ready` (`None`: no TCP listener has
    /// asked for one yet; [`Hub::ensure_secret`] makes it).
    pub secret: Option<Secret>,
    /// A planted fault (`None` outside the gate's fault tests; feature `planted-faults`).
    #[cfg(any(test, feature = "planted-faults"))]
    pub fault: Option<TransportFault>,
}

impl HubConfig {
    /// Whether `fault` is planted (never without the feature `planted-faults`).
    #[cfg(any(test, feature = "planted-faults"))]
    fn planted(&self, fault: TransportFault) -> bool {
        self.fault == Some(fault)
    }

    /// Whether `fault` is planted: never, without the feature `planted-faults`.
    #[cfg(not(any(test, feature = "planted-faults")))]
    fn planted(&self, _fault: TransportFault) -> bool {
        false
    }

    /// A configuration without a file, an editor or a fault.
    pub fn new(server: ServerInfo, mode: Mode) -> Self {
        Self {
            server,
            file_uri: None,
            editor: None,
            mode,
            instance: None,
            workspace_folders: Vec::new(),
            secret: None,
            #[cfg(any(test, feature = "planted-faults"))]
            fault: None,
        }
    }
}

/// A client message, with the client that sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    /// The client.
    pub client: ClientId,
    /// The message (never `Ready`: the hub answers it itself).
    pub message: ClientMessage,
}

/// How far a client is trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// In process, or on the Unix socket: served at once.
    Trusted,
    /// On TCP: served once it presented the secret in `Ready`.
    Pending,
}

struct Slot {
    id: ClientId,
    queue: Arc<ClientQueue>,
    trust: Trust,
}

struct State {
    config: HubConfig,
    clients: Vec<Slot>,
    next_id: ClientId,
    last_cursor: Option<Arc<ServerMessage>>,
    last_snapshot: Option<Arc<ServerMessage>>,
    last_diagnostics: Option<Arc<ServerMessage>>,
}

impl State {
    /// Drops what is kept for `uri` (its cursor, snapshot and diagnostics) and clears it as the
    /// file in focus: a closed file is not replayed to a later `Ready`.
    fn forget_file(&mut self, uri: &str) {
        fn names(message: &Option<Arc<ServerMessage>>, uri: &str) -> bool {
            match message.as_deref() {
                Some(ServerMessage::Cursor { uri: u, .. })
                | Some(ServerMessage::Diagnostics { uri: u, .. }) => u == uri,
                Some(ServerMessage::Snapshot(s)) => s.uri.as_deref() == Some(uri),
                _ => false,
            }
        }
        if names(&self.last_cursor, uri) {
            self.last_cursor = None;
        }
        if names(&self.last_snapshot, uri) {
            self.last_snapshot = None;
        }
        if names(&self.last_diagnostics, uri) {
            self.last_diagnostics = None;
        }
        if self.config.file_uri.as_deref() == Some(uri) {
            self.config.file_uri = None;
        }
    }

    /// Puts `message` on the queue of `slot`; `false` when the client is to be dropped (its
    /// queue overflowed or was closed).
    fn deliver(slot: &Slot, message: &Arc<ServerMessage>) -> bool {
        match slot.queue.push(message.clone()) {
            Pushed::Queued => true,
            Pushed::Overflow | Pushed::Closed => false,
        }
    }

    fn connected(&self, trust: Trust) -> ServerMessage {
        let full = trust == Trust::Trusted || self.config.planted(TransportFault::NoSecretCheck);
        ServerMessage::Connected {
            protocol_version: PROTOCOL_VERSION,
            server: self.config.server.clone(),
            file_uri: full.then(|| self.config.file_uri.clone()).flatten(),
            editor: full.then(|| self.config.editor.clone()).flatten(),
            mode: self.config.mode,
            instance: self.config.instance,
            workspace_folders: if full {
                self.config.workspace_folders.clone()
            } else {
                Vec::new()
            },
        }
    }
}

/// What a pending client is told before its connection is closed.
pub const SECRET_REQUIRED: &str = "this infoview endpoint is TCP: send `ready` with the `secret` of the server's discovery record (oxilean-tui --attach reads it from there); the connection is closed";

/// What a client with another secret is told before its connection is closed.
pub const SECRET_WRONG: &str = "the secret in `ready` is not the one of this server's discovery record; the connection is closed";

/// The hub: cheap to clone, shared by the transports' threads.
#[derive(Clone)]
pub struct Hub {
    state: Arc<Mutex<State>>,
    incoming: Sender<Incoming>,
}

impl Hub {
    /// A hub, and the receiver of the client messages it does not answer itself (`Navigate`,
    /// `SetCursor`).
    pub fn new(config: HubConfig) -> (Hub, Receiver<Incoming>) {
        let (incoming, rx) = mpsc::channel();
        let hub = Hub {
            state: Arc::new(Mutex::new(State {
                config,
                clients: Vec::new(),
                next_id: 1,
                last_cursor: None,
                last_snapshot: None,
                last_diagnostics: None,
            })),
            incoming,
        };
        (hub, rx)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A thread that panicked while holding the lock leaves plain data behind: go on.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The `Connected` message for a trusted client connecting now.
    pub fn connected_message(&self) -> ServerMessage {
        self.lock().connected(Trust::Trusted)
    }

    /// The hub's secret, made now if it has none (a TCP listener asks for it).
    pub fn ensure_secret(&self) -> std::io::Result<Secret> {
        let mut st = self.lock();
        if let Some(s) = &st.config.secret {
            return Ok(s.clone());
        }
        let secret = Secret::generate()?;
        st.config.secret = Some(secret.clone());
        Ok(secret)
    }

    /// The hub's secret, if it has one.
    pub fn secret(&self) -> Option<Secret> {
        self.lock().config.secret.clone()
    }

    /// Changes the workspace folders (for the `Connected` of later clients).
    pub fn set_workspace_folders(&self, folders: Vec<String>) {
        self.lock().config.workspace_folders = folders;
    }

    /// Changes the file in focus (for the `Connected` of later clients). Does not broadcast:
    /// send a `FileFocused` for the clients already connected.
    pub fn set_file_uri(&self, uri: Option<String>) {
        self.lock().config.file_uri = uri;
    }

    /// Changes the editor (for the `Connected` of later clients).
    pub fn set_editor(&self, editor: Option<String>) {
        self.lock().config.editor = editor;
    }

    /// The number of connected clients.
    pub fn client_count(&self) -> usize {
        self.lock().clients.len()
    }

    /// The queue of `client` (its length now, its peak); `None` when it is not connected.
    pub fn queue_stats(&self, client: ClientId) -> Option<QueueStats> {
        self.lock()
            .clients
            .iter()
            .find(|c| c.id == client)
            .map(|c| c.queue.stats())
    }

    /// Sends `message` to every trusted client, and keeps it when it is a cursor, a snapshot or
    /// a diagnostics message (a `Ready` gets the last of each). A `FileClosed` drops what is
    /// kept for that file. Clients that are gone, or whose queue overflowed, are dropped.
    pub fn broadcast(&self, message: ServerMessage) {
        let message = Arc::new(message);
        let mut st = self.lock();
        match &*message {
            ServerMessage::Cursor { .. } => st.last_cursor = Some(message.clone()),
            ServerMessage::Snapshot(_) => st.last_snapshot = Some(message.clone()),
            ServerMessage::Diagnostics { .. } => st.last_diagnostics = Some(message.clone()),
            ServerMessage::FileFocused { uri } => st.config.file_uri = Some(uri.clone()),
            ServerMessage::FileClosed { uri } => {
                if !st.config.planted(TransportFault::ReplayClosedFile) {
                    st.forget_file(uri);
                }
            }
            ServerMessage::Connected { .. } | ServerMessage::Error { .. } => {}
        }
        st.clients
            .retain(|c| c.trust == Trust::Pending || State::deliver(c, &message));
    }

    /// Sends `message` to one client (also a pending one: an `Error`).
    pub fn send_to(&self, client: ClientId, message: ServerMessage) {
        let message = Arc::new(message);
        let mut st = self.lock();
        st.clients
            .retain(|c| c.id != client || State::deliver(c, &message));
    }

    /// Registers a new trusted client: its id and its queue, which starts with `Connected`.
    pub fn register(&self) -> (ClientId, Arc<ClientQueue>) {
        self.register_as(Trust::Trusted)
    }

    /// Registers a new client with `trust`: its id and its queue, which starts with
    /// `Connected` (for a pending client, one that names the server only).
    pub fn register_as(&self, trust: Trust) -> (ClientId, Arc<ClientQueue>) {
        let mut st = self.lock();
        let queue = ClientQueue::new(st.config.planted(TransportFault::UnboundedQueue));
        let trust = if st.config.planted(TransportFault::NoSecretCheck) {
            Trust::Trusted
        } else {
            trust
        };
        let id = st.next_id;
        st.next_id += 1;
        if !st.config.planted(TransportFault::NoConnectedOnAccept) {
            // The queue is new and empty: the push cannot fail.
            let _ = queue.push(Arc::new(st.connected(trust)));
        }
        st.clients.push(Slot {
            id,
            queue: queue.clone(),
            trust,
        });
        (id, queue)
    }

    /// Removes a client (its queue ends).
    pub fn unregister(&self, client: ClientId) {
        self.lock().clients.retain(|c| {
            if c.id == client {
                c.queue.close();
                false
            } else {
                true
            }
        });
    }

    /// Sends a pending client its one `Error` and drops it (its writer sends the error, then
    /// closes the connection).
    fn refuse(st: &mut State, client: ClientId, text: &str) {
        let error = Arc::new(ServerMessage::Error {
            message: text.to_string(),
        });
        st.clients.retain(|c| {
            if c.id == client {
                let _ = c.queue.push(error.clone());
                c.queue.close();
                false
            } else {
                true
            }
        });
    }

    /// When `client` is pending, sends it its one `Error` and drops it, and returns `true`
    /// (a line of a pending client that is not a message, or of a type the hub does not know).
    pub fn refuse_if_pending(&self, client: ClientId) -> bool {
        let mut st = self.lock();
        let pending = st
            .clients
            .iter()
            .any(|c| c.id == client && c.trust == Trust::Pending);
        if pending {
            Self::refuse(&mut st, client, SECRET_REQUIRED);
        }
        pending
    }

    /// Handles a message of `client`: `Ready` is answered here (the last cursor, snapshot and
    /// diagnostics; an `Error` when the client's protocol version differs; for a pending client
    /// the secret is checked first); every other message of a trusted client goes to the hub's
    /// receiver, and of a pending client closes its connection.
    pub fn handle(&self, client: ClientId, message: ClientMessage) {
        let mut st = self.lock();
        let Some(trust) = st.clients.iter().find(|c| c.id == client).map(|c| c.trust) else {
            return;
        };
        match message {
            ClientMessage::Ready {
                protocol_version,
                secret,
                ..
            } => {
                if st.config.planted(TransportFault::IgnoreReady) {
                    return;
                }
                let mut replies: Vec<Arc<ServerMessage>> = Vec::new();
                if trust == Trust::Pending {
                    let accepted = match (&st.config.secret, &secret) {
                        (Some(own), Some(given)) => own.matches(given),
                        _ => false,
                    };
                    if !accepted {
                        let text = if secret.is_some() {
                            SECRET_WRONG
                        } else {
                            SECRET_REQUIRED
                        };
                        Self::refuse(&mut st, client, text);
                        return;
                    }
                    if let Some(slot) = st.clients.iter_mut().find(|c| c.id == client) {
                        slot.trust = Trust::Trusted;
                    }
                    // A second `Connected`, now naming the session (file, editor, workspace
                    // folders), which the first one did not.
                    replies.push(Arc::new(st.connected(Trust::Trusted)));
                }
                match protocol_version {
                    Some(v) if v != PROTOCOL_VERSION => {
                        replies = vec![Arc::new(ServerMessage::Error {
                            message: format!(
                                "protocol version {v} is not supported: this server speaks version {PROTOCOL_VERSION}"
                            ),
                        })]
                    }
                    _ => replies.extend(
                        [&st.last_cursor, &st.last_snapshot, &st.last_diagnostics]
                            .into_iter()
                            .flatten()
                            .cloned(),
                    ),
                }
                st.clients
                    .retain(|c| c.id != client || replies.iter().all(|r| State::deliver(c, r)));
            }
            ClientMessage::Navigate { .. } | ClientMessage::SetCursor { .. }
                if trust == Trust::Pending =>
            {
                Self::refuse(&mut st, client, SECRET_REQUIRED);
            }
            other => {
                drop(st);
                // The receiver may be gone (the application stopped listening): nothing to do.
                let _ = self.incoming.send(Incoming {
                    client,
                    message: other,
                });
            }
        }
    }
}
