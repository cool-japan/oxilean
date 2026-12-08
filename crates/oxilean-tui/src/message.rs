//! What the update function receives ([`Msg`]) and what it asks the runner to do ([`Effect`]).

use crate::servers::ServerRow;
use oxilean_infoview::protocol::{ClientMessage, CursorSource, Position, ServerInstance};
use oxilean_infoview::transport::ClientEvent;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};

/// The state of the link to the snapshot producer, as the runner's link thread sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkEvent {
    /// Trying to connect (attempt number, why the last attempt failed).
    Searching {
        /// Attempts so far.
        attempt: u32,
        /// The last error.
        error: Option<String>,
    },
    /// Nothing to follow yet among the recorded servers (the text says why: no server, the
    /// followed server ended and none with its workspace runs, `--server` not live).
    Waiting {
        /// Checks so far.
        attempt: u32,
        /// The status text.
        text: String,
    },
    /// The live servers, for the selector: shown when the choice is not unique, or when the
    /// user asked (`s`).
    Servers {
        /// The live servers, newest first.
        rows: Vec<ServerRow>,
        /// Why the list comes (the text of the choice).
        why: String,
        /// Whether the user asked for it (`s`) rather than the rules.
        requested: bool,
    },
    /// The link connects to this server (it is followed from now on).
    Following(ServerRow),
}

/// One input of the update function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// A key press.
    Key(KeyEvent),
    /// A mouse event.
    Mouse(MouseEvent),
    /// The terminal was resized (columns, rows).
    Resize(u16, u16),
    /// Something from the server (a message, a malformed line, the end of the connection).
    Server(ClientEvent),
    /// The link thread's state.
    Link(LinkEvent),
    /// A short note for the status line (from the runner: cursor file problems and the like).
    Note(String),
    /// The program must end now (the text says why: the terminal input failed, a termination
    /// signal arrived, a thread panicked). The runner restores the terminal and reports it.
    Stop(String),
}

/// What the update asks the runner to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Send a message to the server.
    Send(ClientMessage),
    /// Move the cursor the snapshots are made for. Standalone: the file session moves it
    /// with this source. Attached: sent as `SetCursor`.
    MoveCursor {
        /// The file.
        uri: String,
        /// The position.
        position: Position,
        /// Why it moves.
        source: CursorSource,
    },
    /// Copy text to the system clipboard (OSC 52).
    Copy(String),
    /// List the live servers (the link answers with [`LinkEvent::Servers`]).
    ListServers,
    /// Follow this server from now on.
    PickServer(ServerInstance),
    /// Quit.
    Quit,
}
