//! Which recorded servers are alive: every record of the discovery directory is checked by a
//! handshake (connect, read `Connected`, compare the server process with the record; on TCP,
//! present the record's secret in `ready` and read the second `Connected`, which names the
//! session).
//!
//! A record is **stale** when
//! - its endpoint refuses the connection (the server is gone; for a Unix socket, the socket file
//!   is missing or nobody listens on it),
//! - the program on the endpoint sends no `Connected` within the wait ([`CONNECTED_WAIT`] in
//!   production) or sends something else (another program took over the recorded port),
//! - the `Connected` names another server process than the record (another `oxilean lsp` took
//!   over the recorded port), or
//! - the record cannot be read, or names an endpoint of a kind this version does not know.
//!
//! A record of a live server that speaks another protocol version is not followable either
//! ([`StaleReason::OtherVersion`]). Stale records are skipped by clients; only a starting
//! server removes them ([`sweep_stale`]), and only when the endpoint is proven not to be that
//! server (it refuses, or another server process answers). The checks of one directory run in
//! parallel, so stale records cost one wait in all, not one wait each.

use super::client::{ClientEvent, InfoviewClient, StreamClient};
use super::discovery::{self, DiscoveryRecord, Endpoint};
#[cfg(not(any(test, feature = "planted-faults")))]
use crate::faults::ProbeFault;
#[cfg(any(test, feature = "planted-faults"))]
pub use crate::faults::ProbeFault;
use crate::protocol::{Mode, ServerInfo, ServerInstance, ServerMessage, PROTOCOL_VERSION};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

/// How long a client waits for `Connected` after it connected, in production: 5 seconds. A
/// live server sends `Connected` at once from its accept thread, so the wait only runs out for
/// an endpoint that another program took over (or a server that hangs).
pub const CONNECTED_WAIT: Duration = Duration::from_secs(5);

/// Why a record is not followed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaleReason {
    /// The record file cannot be read (the error).
    Unreadable(String),
    /// The record names an endpoint of a kind this version does not know.
    UnknownTransport,
    /// The endpoint refused the connection (the error).
    Refused(String),
    /// No `Connected` within the wait.
    NoConnected(Duration),
    /// The program on the endpoint is not an infoview server (what it sent).
    NotAPeer(String),
    /// Another server process answered (the instance it named, if any).
    OtherServer {
        /// The instance in its `Connected`.
        found: Option<ServerInstance>,
    },
    /// A live server that speaks another protocol version.
    OtherVersion(u32),
}

impl StaleReason {
    /// A short description for lists.
    pub fn describe(&self) -> String {
        match self {
            StaleReason::Unreadable(e) => format!("unreadable record ({e})"),
            StaleReason::UnknownTransport => "endpoint of a newer kind".to_string(),
            StaleReason::Refused(e) => format!("endpoint refuses ({e})"),
            StaleReason::NoConnected(w) => {
                format!("no handshake within {} ms", w.as_millis())
            }
            StaleReason::NotAPeer(what) => format!("not an infoview server ({what})"),
            StaleReason::OtherServer { found: Some(i) } => {
                format!("another server answers (pid {})", i.pid)
            }
            StaleReason::OtherServer { found: None } => {
                "another server answers (no instance)".to_string()
            }
            StaleReason::OtherVersion(v) => {
                format!("speaks protocol {v}, this program {PROTOCOL_VERSION}")
            }
        }
    }

    /// Whether a starting server may remove the record: the endpoint is proven not to be the
    /// recorded server.
    pub fn removable(&self) -> bool {
        matches!(
            self,
            StaleReason::Refused(_) | StaleReason::OtherServer { .. }
        )
    }
}

/// What a live server said in its `Connected`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveInfo {
    /// The server program.
    pub server: ServerInfo,
    /// The file in focus.
    pub file_uri: Option<String>,
    /// The editor.
    pub editor: Option<String>,
    /// Who produces the snapshots.
    pub mode: Mode,
}

/// The state of one recorded server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerState {
    /// Alive and followable.
    Live(LiveInfo),
    /// Not followable.
    Stale(StaleReason),
}

/// One record of the directory with its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEntry {
    /// The record file.
    pub path: PathBuf,
    /// The process id in the file's name.
    pub pid: u32,
    /// The record (`None` when it could not be read).
    pub record: Option<DiscoveryRecord>,
    /// Its state.
    pub state: ServerState,
}

impl ServerEntry {
    /// Whether the server is alive and followable.
    pub fn is_live(&self) -> bool {
        matches!(self.state, ServerState::Live(_))
    }

    /// The workspace folders of the record (empty without a record).
    pub fn workspace_folders(&self) -> &[String] {
        self.record
            .as_ref()
            .map_or(&[][..], |r| r.workspace_folders.as_slice())
    }

    /// The live information, when alive.
    pub fn live(&self) -> Option<&LiveInfo> {
        match &self.state {
            ServerState::Live(i) => Some(i),
            ServerState::Stale(_) => None,
        }
    }
}

/// How records are checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbeOptions {
    /// The wait for `Connected` ([`CONNECTED_WAIT`] in production).
    pub wait: Duration,
    /// A planted fault (feature `planted-faults`).
    #[cfg(any(test, feature = "planted-faults"))]
    pub fault: Option<ProbeFault>,
}

impl Default for ProbeOptions {
    fn default() -> Self {
        Self {
            wait: CONNECTED_WAIT,
            #[cfg(any(test, feature = "planted-faults"))]
            fault: None,
        }
    }
}

impl ProbeOptions {
    /// Whether `fault` is planted (never without the feature `planted-faults`).
    #[cfg(any(test, feature = "planted-faults"))]
    fn planted(&self, fault: ProbeFault) -> bool {
        self.fault == Some(fault)
    }

    /// Whether `fault` is planted: never, without the feature `planted-faults`.
    #[cfg(not(any(test, feature = "planted-faults")))]
    fn planted(&self, _fault: ProbeFault) -> bool {
        false
    }

    /// The production options with another wait.
    pub fn with_wait(wait: Duration) -> Self {
        Self {
            wait,
            #[cfg(any(test, feature = "planted-faults"))]
            fault: None,
        }
    }
}

/// Checks one record by a handshake.
pub fn probe(record: &DiscoveryRecord, options: &ProbeOptions) -> ServerState {
    if record.endpoint == Endpoint::Unknown {
        return ServerState::Stale(StaleReason::UnknownTransport);
    }
    // On TCP the record holds the secret; the first `Connected` names the server only, and the
    // session (file, editor) comes in the second, after a `ready` with the secret.
    let mut client = match StreamClient::connect_record(record) {
        Ok(c) => c,
        Err(e) => return ServerState::Stale(StaleReason::Refused(e.to_string())),
    };
    let mut pending = record.secret.is_some();
    let deadline = Instant::now() + options.wait;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match client.recv_timeout(left) {
            Ok(ClientEvent::Message(ServerMessage::Connected {
                protocol_version,
                server,
                file_uri,
                editor,
                mode,
                instance,
                ..
            })) => {
                if !options.planted(ProbeFault::IgnoreIdentity)
                    && instance != Some(record.instance())
                {
                    return ServerState::Stale(StaleReason::OtherServer { found: instance });
                }
                if protocol_version != PROTOCOL_VERSION {
                    return ServerState::Stale(StaleReason::OtherVersion(protocol_version));
                }
                if pending {
                    pending = false;
                    let ready = crate::protocol::ClientMessage::Ready {
                        protocol_version: Some(PROTOCOL_VERSION),
                        client: Some("oxilean-infoview probe".to_string()),
                        secret: None,
                    };
                    if let Err(e) = client.send(&ready) {
                        return ServerState::Stale(StaleReason::NotAPeer(e.to_string()));
                    }
                    continue;
                }
                return ServerState::Live(LiveInfo {
                    server,
                    file_uri,
                    editor,
                    mode,
                });
            }
            Ok(ClientEvent::Unknown(_)) => continue,
            // The recorded server refused the record's secret: not followable, but the record
            // is its own (not removable).
            Ok(ClientEvent::Message(ServerMessage::Error { message })) => {
                return ServerState::Stale(StaleReason::NotAPeer(format!(
                    "refused the record's secret: {message}"
                )))
            }
            Ok(ClientEvent::Message(m)) => {
                return ServerState::Stale(StaleReason::NotAPeer(format!(
                    "`{}` before `connected`",
                    m.type_name()
                )))
            }
            Ok(ClientEvent::Malformed(e)) => return ServerState::Stale(StaleReason::NotAPeer(e)),
            Ok(ClientEvent::Disconnected) | Err(RecvTimeoutError::Disconnected) => {
                return ServerState::Stale(StaleReason::NotAPeer(
                    "closed the connection".to_string(),
                ))
            }
            Err(RecvTimeoutError::Timeout) => {
                return ServerState::Stale(StaleReason::NoConnected(options.wait))
            }
        }
    }
}

/// Checks every record of `dir`, in parallel; sorted by start time, newest first.
pub fn probe_dir(dir: &Path, options: &ProbeOptions) -> io::Result<Vec<ServerEntry>> {
    let listed = discovery::list_records(dir)?;
    let mut entries: Vec<ServerEntry> = std::thread::scope(|scope| {
        let handles: Vec<_> = listed
            .into_iter()
            .map(|l| {
                scope.spawn(move || {
                    let state = match &l.record {
                        Ok(r) => probe(r, options),
                        Err(e) => ServerState::Stale(StaleReason::Unreadable(e.clone())),
                    };
                    ServerEntry {
                        path: l.path,
                        pid: l.pid,
                        record: l.record.ok(),
                        state,
                    }
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    entries.sort_by(|a, b| {
        let t = |e: &ServerEntry| e.record.as_ref().map_or(0, |r| r.started_at_ms);
        t(b).cmp(&t(a)).then(a.pid.cmp(&b.pid))
    });
    Ok(entries)
}

/// The live servers of `dir`.
pub fn live_servers(dir: &Path, options: &ProbeOptions) -> io::Result<Vec<ServerEntry>> {
    Ok(probe_dir(dir, options)?
        .into_iter()
        .filter(ServerEntry::is_live)
        .collect())
}

/// Removes the records of `dir` that are proven stale ([`StaleReason::removable`]), with the
/// socket file of a refusing Unix endpoint in `dir`. Returns the removed record files. Called by
/// a starting server; clients never remove records.
pub fn sweep_stale(dir: &Path, options: &ProbeOptions) -> io::Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    for entry in probe_dir(dir, options)? {
        let ServerState::Stale(reason) = &entry.state else {
            continue;
        };
        if !reason.removable() {
            continue;
        }
        if std::fs::remove_file(&entry.path).is_ok() {
            removed.push(entry.path.clone());
        }
        if let (StaleReason::Refused(_), Some(Endpoint::Unix { path })) =
            (reason, entry.record.as_ref().map(|r| &r.endpoint))
        {
            if path.parent() == Some(dir) {
                // Already gone: nothing to do.
                let _ = std::fs::remove_file(path);
            }
        }
    }
    Ok(removed)
}
