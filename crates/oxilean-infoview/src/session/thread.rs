//! [`SessionThread`]: a [`FileSession`] on its own thread, which watches the file and sends a
//! snapshot whenever the file or the cursor changes.

use super::file::{FileSession, PollOutcome, SessionOptions};
use crate::protocol::{CursorSource, Position, ServerMessage};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};

/// What the session thread reports. Each item is a protocol message ready to broadcast
/// ([`crate::transport::Hub::broadcast`]) or to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// A message: `Cursor`, `Snapshot`, `Diagnostics` or `Error`.
    Message(ServerMessage),
}

enum Request {
    Cursor(Position, CursorSource),
    Refresh,
    Shutdown,
}

/// A file session running on its own thread.
///
/// On start it sends `Diagnostics` and the `Snapshot` for the initial cursor. When the file
/// changes (polled every [`SessionOptions::poll_interval`], debounced), it sends `Diagnostics`
/// and a new `Snapshot`. When the cursor moves ([`SessionThread::set_cursor`]), it sends
/// `Cursor` and a new `Snapshot`. An unreadable file gives one `Error` and keeps the last view.
pub struct SessionThread {
    requests: Sender<Request>,
    events: Receiver<SessionEvent>,
    thread: Option<JoinHandle<()>>,
    uri: String,
}

impl SessionThread {
    /// Opens `path` on a new thread with the cursor at `cursor`. Fails when the file cannot be
    /// read.
    pub fn spawn(path: &Path, options: SessionOptions, cursor: Position) -> io::Result<Self> {
        let (req_tx, req_rx) = mpsc::channel::<Request>();
        let (ev_tx, ev_rx) = mpsc::channel::<SessionEvent>();
        let (ready_tx, ready_rx) = mpsc::channel::<io::Result<String>>();
        let path: PathBuf = path.to_path_buf();
        let thread = thread::Builder::new()
            .name("infoview-session".to_string())
            .spawn(move || run(path, options, cursor, req_rx, ev_tx, ready_tx))?;
        let uri = match ready_rx.recv() {
            Ok(Ok(uri)) => uri,
            Ok(Err(e)) => {
                // The thread has ended after reporting the error.
                let _ = thread.join();
                return Err(e);
            }
            Err(_) => {
                let _ = thread.join();
                return Err(io::Error::other(
                    "the session thread ended before it started",
                ));
            }
        };
        Ok(Self {
            requests: req_tx,
            events: ev_rx,
            thread: Some(thread),
            uri,
        })
    }

    /// The file's URI.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// Moves the cursor: the thread sends `Cursor` and a new `Snapshot`.
    pub fn set_cursor(&self, position: Position, source: CursorSource) {
        // A stopped thread has nothing to update.
        let _ = self.requests.send(Request::Cursor(position, source));
    }

    /// Asks for the current snapshot and diagnostics again.
    pub fn refresh(&self) {
        let _ = self.requests.send(Request::Refresh);
    }

    /// The events.
    pub fn events(&self) -> &Receiver<SessionEvent> {
        &self.events
    }

    /// Stops the thread.
    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        let _ = self.requests.send(Request::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for SessionThread {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(
    path: PathBuf,
    options: SessionOptions,
    mut cursor: Position,
    requests: Receiver<Request>,
    events: Sender<SessionEvent>,
    ready: Sender<io::Result<String>>,
) {
    let interval = options.poll_interval;
    let mut session = match FileSession::open(&path, options) {
        Ok(s) => s,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    if ready.send(Ok(session.uri().to_string())).is_err() {
        return;
    }
    let send = |m: ServerMessage| events.send(SessionEvent::Message(m)).is_ok();
    let send_state = |session: &FileSession, cursor: Position| {
        send(session.diagnostics_message())
            && send(ServerMessage::Snapshot(Box::new(session.snapshot(cursor))))
    };
    if !send_state(&session, cursor) {
        return;
    }
    loop {
        match requests.recv_timeout(interval) {
            Ok(Request::Shutdown) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(Request::Cursor(position, source)) => {
                cursor = position;
                let snapshot = session.snapshot(cursor);
                let cursor_message = ServerMessage::Cursor {
                    uri: session.uri().to_string(),
                    position: snapshot.position,
                    source,
                };
                if !send(cursor_message) || !send(ServerMessage::Snapshot(Box::new(snapshot))) {
                    return;
                }
            }
            Ok(Request::Refresh) => {
                if !send_state(&session, cursor) {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => match session.poll() {
                PollOutcome::Reelaborated(_) => {
                    if !send_state(&session, cursor) {
                        return;
                    }
                }
                PollOutcome::Error(message) => {
                    if !send(ServerMessage::Error { message }) {
                        return;
                    }
                }
                PollOutcome::Unchanged | PollOutcome::Pending => {}
            },
        }
    }
}
