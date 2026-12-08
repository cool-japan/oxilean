//! The snapshot sources. Each runs on its own thread and feeds the event loop's channel with
//! [`Msg`]s; the loop talks back through a [`Backend`].
//!
//! - **Standalone** (`oxilean-tui FILE`): a [`SessionThread`] elaborates the file and watches
//!   it; its messages go through a [`Hub`] in standalone mode to an [`InProcessClient`], so the
//!   TUI receives exactly the protocol stream an attached TUI receives (`Connected` first, the
//!   last cursor, snapshot and diagnostics on `Ready`). Cursor moves go straight to the session
//!   with their source. A cursor file is watched by a second thread.
//! - **Attach** (`oxilean-tui --attach`): the link thread of [`super::link`] chooses a server
//!   among the recorded ones, connects, forwards its events, sends the TUI's messages, and
//!   reconnects after a failure or a disconnect.

use super::cli::{char_to_utf16, parse_cursor_file, CharCursor};
use super::link::LinkCommand;
use crate::message::Msg;
use oxilean_infoview::protocol::{
    ClientMessage, CursorSource, Mode, Position, ServerInfo, ServerInstance,
};
use oxilean_infoview::session::{file_uri, SessionEvent, SessionOptions, SessionThread};
use oxilean_infoview::transport::{ClientEvent, Hub, HubConfig, InProcessClient, InfoviewClient};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

/// How often the cursor file is looked at.
pub const CURSOR_FILE_POLL: Duration = Duration::from_millis(100);

/// What the standalone source thread is asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// Send a message to the hub (as the in-process client).
    Send(ClientMessage),
    /// Move the cursor to a protocol position.
    Move(Position, CursorSource),
    /// Move the cursor to a character position (converted with the file's text).
    MoveChars(CharCursor, CursorSource),
    /// Stop.
    Shutdown,
}

/// The loop's handle on the source.
pub enum Backend {
    /// The standalone source thread.
    Standalone(Sender<Control>),
    /// The attach link thread.
    Attach(Sender<LinkCommand>),
}

impl Backend {
    /// Sends a message to the server.
    pub fn send(&self, message: ClientMessage) {
        // A stopped source has nothing to receive: the loop learns it from its own channel.
        let _ = match self {
            Backend::Standalone(tx) => tx.send(Control::Send(message)).is_ok(),
            Backend::Attach(tx) => tx.send(LinkCommand::Send(message)).is_ok(),
        };
    }

    /// Asks the attach link for the live servers (standalone: nothing).
    pub fn list_servers(&self) {
        if let Backend::Attach(tx) = self {
            let _ = tx.send(LinkCommand::ListServers);
        }
    }

    /// Asks the attach link to follow `instance` (standalone: nothing).
    pub fn pick_server(&self, instance: ServerInstance) {
        if let Backend::Attach(tx) = self {
            let _ = tx.send(LinkCommand::Pick(instance));
        }
    }

    /// Moves the cursor (standalone: in the session, with its source; attached: `SetCursor`).
    pub fn move_cursor(&self, uri: String, position: Position, source: CursorSource) {
        let _ = match self {
            Backend::Standalone(tx) => tx.send(Control::Move(position, source)).is_ok(),
            Backend::Attach(tx) => tx
                .send(LinkCommand::Send(ClientMessage::SetCursor {
                    uri,
                    position,
                }))
                .is_ok(),
        };
    }

    /// Stops the source thread.
    pub fn shutdown(&self) {
        if let Backend::Standalone(tx) = self {
            let _ = tx.send(Control::Shutdown);
        }
    }
}

/// The server information of the standalone hub.
pub fn standalone_server() -> ServerInfo {
    ServerInfo::new("oxilean-tui".to_string(), crate::VERSION.to_string())
}

/// The protocol position of a character cursor in `path`'s current text (clamped to it).
fn position_in(path: &Path, cursor: CharCursor) -> Position {
    match fs::read_to_string(path) {
        Ok(text) => {
            let (line, character) = char_to_utf16(&text, cursor);
            Position::lsp(line, character)
        }
        Err(_) => Position::lsp(cursor.line, cursor.col),
    }
}

/// Starts the standalone source for `path` with the cursor at `initial` (character position)
/// and, when given, a watched cursor file.
pub fn start_standalone(
    path: &Path,
    initial: Option<CharCursor>,
    cursor_file: Option<PathBuf>,
    app: Sender<Msg>,
) -> io::Result<Backend> {
    let start = initial.map_or(Position::lsp(0, 0), |c| position_in(path, c));
    let session = SessionThread::spawn(path, SessionOptions::default(), start)?;
    let uri = file_uri(path);
    let mut config = HubConfig::new(standalone_server(), Mode::Standalone);
    config.file_uri = Some(uri);
    let (hub, incoming) = Hub::new(config);
    let client = InProcessClient::connect(&hub);
    let (tx, rx) = mpsc::channel::<Control>();
    let file = path.to_path_buf();
    let initial_source = if initial.is_some() {
        Some(CursorSource::CommandLine)
    } else {
        None
    };
    let app_for_source = app.clone();
    // Set when the standalone thread ends (shutdown, or the program gone): the cursor-file
    // watcher then ends too, at its next poll, whether or not the file changed.
    let stopped = Arc::new(AtomicBool::new(false));
    let stopped_by_source = Arc::clone(&stopped);
    thread::Builder::new()
        .name("tui-standalone".to_string())
        .spawn(move || {
            let _done = SetOnDrop(stopped_by_source);
            standalone_loop(StandaloneParts {
                session,
                hub,
                incoming,
                client,
                control: rx,
                app: app_for_source,
                file,
                initial: initial_source.map(|s| (start, s)),
            })
        })?;
    if let Some(cf) = cursor_file {
        let tx2 = tx.clone();
        let target = path.to_path_buf();
        thread::Builder::new()
            .name("tui-cursor-file".to_string())
            .spawn(move || watch_cursor_file(&cf, &target, &tx2, &app, &stopped))?;
    }
    Ok(Backend::Standalone(tx))
}

/// Sets its flag when dropped (when the thread that holds it ends, normally or not).
struct SetOnDrop(Arc<AtomicBool>);

impl Drop for SetOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

struct StandaloneParts {
    session: SessionThread,
    hub: Hub,
    incoming: Receiver<oxilean_infoview::transport::Incoming>,
    client: InProcessClient,
    control: Receiver<Control>,
    app: Sender<Msg>,
    file: PathBuf,
    initial: Option<(Position, CursorSource)>,
}

fn standalone_loop(p: StandaloneParts) {
    let StandaloneParts {
        session,
        hub,
        incoming,
        mut client,
        control,
        app,
        file,
        initial,
    } = p;
    // The command-line cursor is reported with its source once the session runs.
    if let Some((pos, source)) = initial {
        session.set_cursor(pos, source);
    }
    loop {
        match session.events().recv_timeout(Duration::from_millis(15)) {
            Ok(SessionEvent::Message(m)) => hub.broadcast(m),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let _ = app.send(Msg::Server(ClientEvent::Disconnected));
                return;
            }
        }
        loop {
            match control.try_recv() {
                Ok(Control::Send(m)) => {
                    let _ = client.send(&m);
                }
                Ok(Control::Move(pos, source)) => session.set_cursor(pos, source),
                Ok(Control::MoveChars(c, source)) => {
                    session.set_cursor(position_in(&file, c), source)
                }
                Ok(Control::Shutdown) | Err(TryRecvError::Disconnected) => {
                    session.shutdown();
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        // `Navigate` / `SetCursor` from the in-process client (not sent by this TUI, which
        // moves the cursor directly; kept for completeness of the protocol).
        while let Ok(inc) = incoming.try_recv() {
            match inc.message {
                ClientMessage::SetCursor { position, .. }
                | ClientMessage::Navigate { position, .. } => {
                    session.set_cursor(position, CursorSource::Client)
                }
                ClientMessage::Ready { .. } => {}
                // A message of a newer protocol crate (the protocol types are non_exhaustive): ignored.
                _ => {}
            }
        }
        while let Ok(ev) = client.try_recv() {
            if app.send(Msg::Server(ev)).is_err() {
                session.shutdown();
                return;
            }
        }
    }
}

fn stamp(path: &Path) -> Option<(Option<SystemTime>, u64)> {
    fs::metadata(path)
        .ok()
        .map(|m| (m.modified().ok(), m.len()))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Watches the cursor file `cf`: on every change, a cursor for `target` moves the cursor; a
/// cursor for another file or a malformed line gives a note. Ends when `stopped` is set (the
/// standalone source ended), at the next poll, or when its messages have no receiver.
pub fn watch_cursor_file(
    cf: &Path,
    target: &Path,
    tx: &Sender<Control>,
    app: &Sender<Msg>,
    stopped: &AtomicBool,
) {
    let mut last: Option<(Option<SystemTime>, u64)> = None;
    let mut last_text = String::new();
    loop {
        if stopped.load(Ordering::SeqCst) {
            return;
        }
        let now = stamp(cf);
        if now.is_some() && now != last {
            last = now;
            if let Ok(text) = fs::read_to_string(cf) {
                if text != last_text {
                    last_text = text.clone();
                    match parse_cursor_file(&text) {
                        Ok((path, cursor)) => {
                            if same_file(&path, target) {
                                if tx
                                    .send(Control::MoveChars(cursor, CursorSource::CursorFile))
                                    .is_err()
                                {
                                    return;
                                }
                            } else if app
                                .send(Msg::Note(format!(
                                    "cursor file names {}, not this file",
                                    path.display()
                                )))
                                .is_err()
                            {
                                return;
                            }
                        }
                        Err(e) => {
                            if app.send(Msg::Note(e)).is_err() {
                                return;
                            }
                        }
                    }
                }
            }
        }
        thread::sleep(CURSOR_FILE_POLL);
    }
}
