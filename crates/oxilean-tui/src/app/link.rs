//! The attach link (`oxilean-tui --attach`): a thread that finds the server to follow,
//! connects, forwards the server's events to the event loop and the TUI's messages to the
//! server, and reconnects.
//!
//! - **An endpoint** (`--attach 127.0.0.1:PORT`, `--attach unix:PATH`): connect there, and
//!   again once a second after a failure or a disconnect ([`LinkEvent::Searching`]). A TCP
//!   endpoint serves only a client that presents the secret of its discovery record, so the
//!   link looks for the record that names the endpoint in the discovery directory
//!   ([`LinkConfig::records_dir`]) before every connection; without one it says so.
//! - **The discovery directory** (`--attach`, `--attach DIR`): every check lists the records
//!   and checks them by a handshake in parallel ([`probe_dir`]; stale records are skipped),
//!   then chooses by the rules of [`crate::servers`]: follow one ([`LinkEvent::Following`]),
//!   offer the selector ([`LinkEvent::Servers`]), or wait ([`LinkEvent::Waiting`]); a check
//!   runs once a second until a server is followed. When the followed server ends, only a server
//!   with the same workspace folders is followed again, and the status bar says so. A choice in
//!   the selector ([`LinkCommand::Pick`]) is followed at once, also while another server is
//!   followed. `s` lists the live servers at any time ([`LinkCommand::ListServers`]).

use super::cli::AttachTarget;
use crate::message::{LinkEvent, Msg};
#[cfg(any(test, feature = "planted-faults"))]
use crate::servers::ChoiceFault;
use crate::servers::{choice_text, choose, now_ms, Choice, ChoiceContext, Explicit, ServerRow};
use oxilean_infoview::protocol::{ClientMessage, ServerInstance};
use oxilean_infoview::transport::{
    list_records, probe_dir, ClientEvent, DiscoveryRecord, Endpoint, InfoviewClient, ProbeOptions,
    ServerEntry, StreamClient,
};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::Duration;

/// How often the link checks again when it follows nothing.
pub const RECONNECT_DELAY: Duration = Duration::from_millis(1000);

/// What the event loop asks the link to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkCommand {
    /// Send a message to the followed server (dropped while none is followed).
    Send(ClientMessage),
    /// List the live servers ([`LinkEvent::Servers`] with `requested`).
    ListServers,
    /// Follow this server from now on.
    Pick(ServerInstance),
}

/// How the link chooses and checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkConfig {
    /// The current directory (the workspace rule).
    pub cwd: Option<PathBuf>,
    /// The checks of the records (the production wait for `Connected`).
    pub probe: ProbeOptions,
    /// A planted fault of the choice (feature `planted-faults`).
    #[cfg(any(test, feature = "planted-faults"))]
    pub fault: Option<ChoiceFault>,
    /// Where an explicit TCP endpoint's record (with its secret) is looked for (the discovery
    /// directory: `--infoview-dir`, else the default one).
    pub records_dir: Option<PathBuf>,
}

impl Default for LinkConfig {
    fn default() -> Self {
        Self {
            cwd: std::env::current_dir().ok(),
            probe: ProbeOptions::default(),
            #[cfg(any(test, feature = "planted-faults"))]
            fault: None,
            records_dir: oxilean_infoview::transport::default_dir(),
        }
    }
}

/// The record in `dir` that names `endpoint` (the newest server's, when several do).
fn record_of_endpoint(dir: &Path, endpoint: &Endpoint) -> Option<DiscoveryRecord> {
    list_records(dir)
        .ok()?
        .into_iter()
        .filter_map(|l| l.record.ok())
        .filter(|r| &r.endpoint == endpoint)
        .max_by_key(|r| r.started_at_ms)
}

/// Connects to an explicit endpoint: a TCP endpoint with the secret of the record that names
/// it in `records_dir`, a Unix socket as it is.
fn connect_endpoint(endpoint: &Endpoint, records_dir: Option<&Path>) -> io::Result<StreamClient> {
    match endpoint {
        Endpoint::Tcp { .. } => {
            let record = records_dir.and_then(|d| record_of_endpoint(d, endpoint));
            match record {
                Some(r) => StreamClient::connect_record(&r),
                None => Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "no discovery record in {} names {}: a TCP endpoint serves only a client that presents the secret of its record (attach by the discovery directory, or pass --infoview-dir DIR)",
                        records_dir.map_or_else(|| "the discovery directory".to_string(), |d| d.display().to_string()),
                        endpoint.describe()
                    ),
                )),
            }
        }
        _ => StreamClient::connect(endpoint),
    }
}

/// Starts the link with the default configuration (the current directory, the production
/// checks).
pub fn start_attach(target: AttachTarget, app: Sender<Msg>) -> io::Result<super::source::Backend> {
    start_attach_with(target, LinkConfig::default(), app)
}

/// Starts the link.
pub fn start_attach_with(
    target: AttachTarget,
    config: LinkConfig,
    app: Sender<Msg>,
) -> io::Result<super::source::Backend> {
    let (tx, rx) = mpsc::channel::<LinkCommand>();
    thread::Builder::new()
        .name("tui-attach".to_string())
        .spawn(move || match target {
            AttachTarget::Endpoint(e) => {
                endpoint_loop(&e, config.records_dir.as_deref(), &rx, &app)
            }
            AttachTarget::Discovery { dir, explicit } => {
                discovery_loop(&dir, &explicit, &config, &rx, &app)
            }
        })?;
    Ok(super::source::Backend::Attach(tx))
}

/// How a connection ended.
enum SessionEnd {
    /// The server closed it (or it broke).
    Disconnected,
    /// The user chose another server.
    Pick(ServerInstance),
    /// The event loop is gone.
    Quit,
}

/// Forwards events and commands on one connection until it ends. `list` answers
/// [`LinkCommand::ListServers`].
fn session(
    mut client: StreamClient,
    commands: &Receiver<LinkCommand>,
    app: &Sender<Msg>,
    list: &dyn Fn() -> Option<LinkEvent>,
    current: Option<ServerInstance>,
) -> SessionEnd {
    loop {
        loop {
            match commands.try_recv() {
                Ok(LinkCommand::Send(m)) => {
                    // A failed write shows up as a disconnect on the reader.
                    let _ = client.send(&m);
                }
                Ok(LinkCommand::ListServers) => {
                    if let Some(event) = list() {
                        if app.send(Msg::Link(event)).is_err() {
                            return SessionEnd::Quit;
                        }
                    }
                }
                Ok(LinkCommand::Pick(i)) if Some(i) == current => {}
                Ok(LinkCommand::Pick(i)) => return SessionEnd::Pick(i),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return SessionEnd::Quit,
            }
        }
        match client.recv_timeout(Duration::from_millis(20)) {
            Ok(ev) => {
                let end = ev == ClientEvent::Disconnected;
                if app.send(Msg::Server(ev)).is_err() {
                    return SessionEnd::Quit;
                }
                if end {
                    return SessionEnd::Disconnected;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if app.send(Msg::Server(ClientEvent::Disconnected)).is_err() {
                    return SessionEnd::Quit;
                }
                return SessionEnd::Disconnected;
            }
        }
    }
}

/// What the wait between two checks brought.
enum Waited {
    /// Nothing: check again.
    Timeout,
    /// The user chose a server.
    Pick(ServerInstance),
    /// The event loop is gone.
    Quit,
}

/// Waits `RECONNECT_DELAY`, answering the commands (`list` for [`LinkCommand::ListServers`];
/// messages to a server are dropped: none is followed).
fn wait_between(
    commands: &Receiver<LinkCommand>,
    app: &Sender<Msg>,
    list: &dyn Fn() -> Option<LinkEvent>,
) -> Waited {
    let step = Duration::from_millis(50);
    let mut waited = Duration::ZERO;
    while waited < RECONNECT_DELAY {
        match commands.recv_timeout(step) {
            Ok(LinkCommand::Pick(i)) => return Waited::Pick(i),
            Ok(LinkCommand::ListServers) => {
                if let Some(event) = list() {
                    if app.send(Msg::Link(event)).is_err() {
                        return Waited::Quit;
                    }
                }
            }
            Ok(LinkCommand::Send(_)) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Waited::Quit,
        }
        waited += step;
    }
    Waited::Timeout
}

fn endpoint_loop(
    endpoint: &Endpoint,
    records_dir: Option<&Path>,
    commands: &Receiver<LinkCommand>,
    app: &Sender<Msg>,
) {
    let mut attempt: u32 = 0;
    let none = || None;
    loop {
        attempt += 1;
        match connect_endpoint(endpoint, records_dir) {
            Ok(client) => {
                attempt = 0;
                if let SessionEnd::Quit = session(client, commands, app, &none, None) {
                    return;
                }
            }
            Err(e) => {
                let event = Msg::Link(LinkEvent::Searching {
                    attempt,
                    error: Some(e.to_string()),
                });
                if app.send(event).is_err() {
                    return;
                }
            }
        }
        if let Waited::Quit = wait_between(commands, app, &none) {
            return;
        }
    }
}

/// The live servers of `dir` as rows, and how many records were stale.
fn live_rows(
    dir: &Path,
    probe: &ProbeOptions,
) -> Result<(Vec<ServerEntry>, Vec<ServerRow>), String> {
    let entries = probe_dir(dir, probe).map_err(|e| format!("{}: {e}", dir.display()))?;
    let now = now_ms();
    let rows = entries
        .iter()
        .filter_map(|e| ServerRow::from_entry(e, now))
        .collect();
    Ok((entries, rows))
}

/// The answer to `s`: every live server.
fn servers_event(
    dir: &Path,
    probe: &ProbeOptions,
    current: Option<ServerInstance>,
) -> Option<LinkEvent> {
    let (entries, rows) = live_rows(dir, probe).ok()?;
    let stale = entries.len() - rows.len();
    let followed = current
        .and_then(|c| rows.iter().find(|r| r.instance == c))
        .map_or_else(
            || "following none".to_string(),
            |r| format!("following pid {}", r.pid()),
        );
    let why = format!(
        "{} live server{} in {} ({stale} stale skipped); {followed}",
        rows.len(),
        if rows.len() == 1 { "" } else { "s" },
        dir.display()
    );
    Some(LinkEvent::Servers {
        rows,
        why,
        requested: true,
    })
}

fn discovery_loop(
    dir: &Path,
    explicit: &Explicit,
    config: &LinkConfig,
    commands: &Receiver<LinkCommand>,
    app: &Sender<Msg>,
) {
    let mut ctx = ChoiceContext {
        cwd: config.cwd.clone(),
        explicit: explicit.clone(),
        same_workspace_as: None,
        #[cfg(any(test, feature = "planted-faults"))]
        fault: config.fault,
    };
    let mut picked: Option<ServerInstance> = None;
    let mut offered: Option<Vec<ServerInstance>> = None;
    let mut attempt: u32 = 0;
    loop {
        attempt += 1;
        let (entries, live) = match live_rows(dir, &config.probe) {
            Ok(x) => x,
            Err(e) => {
                let text = format!("cannot read the discovery directory {e}");
                if app
                    .send(Msg::Link(LinkEvent::Waiting { attempt, text }))
                    .is_err()
                {
                    return;
                }
                match wait_between(commands, app, &|| None) {
                    Waited::Quit => return,
                    Waited::Pick(i) => picked = Some(i),
                    Waited::Timeout => {}
                }
                continue;
            }
        };
        let stale = entries.len() - live.len();
        let chosen = picked.and_then(|p| live.iter().position(|r| r.instance == p));
        let choice = match chosen {
            Some(i) => Choice::Follow(i, crate::servers::FollowWhy::ExplicitPid),
            None => {
                picked = None;
                choose(&live, &ctx)
            }
        };
        match choice {
            Choice::Follow(i, _) => {
                let row = live[i].clone();
                let record = entries
                    .iter()
                    .find(|e| e.record.as_ref().map(|r| r.instance()) == Some(row.instance))
                    .and_then(|e| e.record.clone());
                // The record's secret goes into `ready` (required on a TCP endpoint).
                let client = record.map(|r| StreamClient::connect_record(&r));
                match client {
                    Some(Ok(client)) => {
                        offered = None;
                        attempt = 0;
                        if app
                            .send(Msg::Link(LinkEvent::Following(row.clone())))
                            .is_err()
                        {
                            return;
                        }
                        let current = Some(row.instance);
                        let list = || servers_event(dir, &config.probe, current);
                        match session(client, commands, app, &list, current) {
                            SessionEnd::Quit => return,
                            SessionEnd::Pick(i) => {
                                picked = Some(i);
                                ctx.same_workspace_as = None;
                                continue;
                            }
                            SessionEnd::Disconnected => {
                                ctx.same_workspace_as = Some(row.workspace_folders.clone());
                                picked = None;
                            }
                        }
                    }
                    Some(Err(e)) => {
                        let text = format!(
                            "pid {} ({}) did not accept the connection: {e}",
                            row.pid(),
                            row.workspace_label()
                        );
                        if app
                            .send(Msg::Link(LinkEvent::Waiting { attempt, text }))
                            .is_err()
                        {
                            return;
                        }
                    }
                    None => {}
                }
            }
            Choice::Ask(indices, _) => {
                let rows: Vec<ServerRow> = indices
                    .iter()
                    .filter_map(|i| live.get(*i).cloned())
                    .collect();
                let ids: Vec<ServerInstance> = rows.iter().map(|r| r.instance).collect();
                if offered.as_ref() != Some(&ids) {
                    let why = choice_text(&live, &choose(&live, &ctx), stale);
                    let event = LinkEvent::Servers {
                        rows,
                        why,
                        requested: false,
                    };
                    if app.send(Msg::Link(event)).is_err() {
                        return;
                    }
                    offered = Some(ids);
                }
            }
            Choice::Wait(why) => {
                offered = None;
                let text = crate::servers::wait_text(&why, &entries, stale);
                if app
                    .send(Msg::Link(LinkEvent::Waiting { attempt, text }))
                    .is_err()
                {
                    return;
                }
            }
        }
        let list = || servers_event(dir, &config.probe, None);
        match wait_between(commands, app, &list) {
            Waited::Quit => return,
            Waited::Pick(i) => {
                picked = Some(i);
                ctx.same_workspace_as = None;
            }
            Waited::Timeout => {}
        }
    }
}
