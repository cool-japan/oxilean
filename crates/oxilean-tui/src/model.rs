//! The model: everything the TUI knows. It is changed only by [`crate::update::update`] and
//! read by [`crate::view::view`].

use crate::scene::content::Zoom;
use crate::scene::nav::RowRef;
use crate::scene::Scene;
use crate::theme::ThemeKind;
use oxilean_infoview::protocol::{
    CursorSource, Diagnostic, Mode, Position, ProofState, ServerInfo, Snapshot,
};

/// The five display modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum DisplayMode {
    /// Mode 1: Before / Current / After columns.
    Compact,
    /// Mode 2 (the default): every step as a box in a layered tree.
    #[default]
    Tableau,
    /// Mode 3: a steps sidebar beside the current state.
    Tree,
    /// Mode 4: data flow.
    DataFlow,
    /// Mode 5: effect flow: the effect slot's named state (no graph in this release: OxiLean
    /// does not elaborate `do` blocks).
    EffectFlow,
}

impl DisplayMode {
    /// Every mode, in the cycling order.
    pub const ALL: [DisplayMode; 5] = [
        DisplayMode::Compact,
        DisplayMode::Tableau,
        DisplayMode::Tree,
        DisplayMode::DataFlow,
        DisplayMode::EffectFlow,
    ];

    /// The name shown in the frame.
    pub fn name(self) -> &'static str {
        match self {
            DisplayMode::Compact => "Compact",
            DisplayMode::Tableau => "Semantic tableau",
            DisplayMode::Tree => "Compact tree",
            DisplayMode::DataFlow => "Data flow",
            DisplayMode::EffectFlow => "Effect flow",
        }
    }

    /// The mode's number (1–5).
    pub fn number(self) -> usize {
        Self::ALL
            .iter()
            .position(|m| *m == self)
            .map_or(0, |i| i + 1)
    }

    /// The next mode (cycling).
    pub fn next(self) -> Self {
        Self::ALL[self.number() % Self::ALL.len()]
    }

    /// The previous mode (cycling).
    pub fn prev(self) -> Self {
        Self::ALL[(self.number() + Self::ALL.len() - 2) % Self::ALL.len()]
    }

    /// Whether the mode draws a graph scene (mode 5 has no graph in this release: it shows the
    /// effect slot's named state).
    pub fn is_graph(self) -> bool {
        matches!(self, DisplayMode::Tableau | DisplayMode::DataFlow)
    }

    /// The mode for a command-line name (`compact`, `tableau`, `tree`, `data-flow`,
    /// `effect-flow`, or the number).
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "1" | "compact" => Some(DisplayMode::Compact),
            "2" | "tableau" | "semantic-tableau" => Some(DisplayMode::Tableau),
            "3" | "tree" | "compact-tree" => Some(DisplayMode::Tree),
            "4" | "data-flow" | "dataflow" => Some(DisplayMode::DataFlow),
            "5" | "effect-flow" | "effectflow" => Some(DisplayMode::EffectFlow),
            _ => None,
        }
    }
}

/// Where the snapshots come from (known before the first message).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// `oxilean-tui FILE`: the TUI elaborates the file itself.
    Standalone {
        /// The file as given on the command line.
        file: String,
    },
    /// `oxilean-tui --attach`: the side channel of `oxilean lsp`.
    Attach {
        /// The endpoint as described to the user (a discovery file, a port, a socket).
        endpoint: String,
    },
}

/// The state of the connection to the snapshot producer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    /// Not connected yet: looking for the server.
    Searching {
        /// Connection attempts so far.
        attempt: u32,
        /// Why the last attempt failed.
        last_error: Option<String>,
    },
    /// Connected.
    Connected {
        /// The server program.
        server: ServerInfo,
        /// Who produces the snapshots.
        mode: Mode,
        /// The file in focus.
        file_uri: Option<String>,
        /// The editor the server follows.
        editor: Option<String>,
    },
    /// The connection broke; reconnecting.
    Lost {
        /// What happened.
        reason: String,
        /// Reconnection attempts so far.
        attempt: u32,
        /// The file that was in focus.
        file_uri: Option<String>,
    },
}

/// An overlay over the main frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overlay {
    /// The key bindings.
    Help,
    /// What colours and marks mean.
    Legend,
    /// The declarations of the file, to jump between them.
    Outline {
        /// The highlighted entry.
        highlighted: usize,
    },
    /// The live language servers, to choose the one to follow.
    Servers {
        /// The servers, newest first.
        rows: Vec<crate::servers::ServerRow>,
        /// The highlighted row.
        highlighted: usize,
        /// Why the list is shown.
        why: String,
    },
    /// A full message.
    Message {
        /// The title.
        title: String,
        /// The text.
        text: String,
    },
}

/// The cursor the snapshots are made for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorInfo {
    /// The file.
    pub uri: String,
    /// The position.
    pub position: Position,
    /// Where it came from.
    pub source: CursorSource,
}

/// The state of a graph mode: the semantic tableau (mode 2) and the data-flow graph (mode 4)
/// each have their own, kept when the mode changes (a selected row of one graph means nothing
/// in the other).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TableauState {
    /// Roots at the bottom.
    pub flip: bool,
    /// Detail per box.
    pub zoom: Zoom,
    /// Top-left scene cell shown at the viewport's top-left.
    pub camera: (i32, i32),
    /// The selected row.
    pub selection: Option<RowRef>,
}

/// The state of the compact mode (kept when the mode changes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompactState {
    /// Show the Before column.
    pub show_before: bool,
    /// Show the After column.
    pub show_after: bool,
    /// The selected row of the Current column.
    pub selected: usize,
}

impl Default for CompactState {
    fn default() -> Self {
        Self {
            show_before: true,
            show_after: true,
            selected: 0,
        }
    }
}

/// The state of the compact tree (kept when the mode changes).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TreeState {
    /// The selected row of the state pane.
    pub selected: usize,
    /// Horizontal scroll of the steps sidebar.
    pub sidebar_scroll: u16,
}

/// What a mouse click on a drawn area does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClickAction {
    /// Select a row of the tableau.
    SelectRow(RowRef),
    /// Select a row of the compact or tree state.
    SelectItem(usize),
    /// Move the cursor to a position (a step in the sidebar).
    MoveCursor(Position),
    /// Pick a declaration in the selector.
    PickOutline(usize),
    /// Follow a server of the server selector.
    PickServer(oxilean_infoview::protocol::ServerInstance),
    /// Show a full message.
    ShowMessage {
        /// The title.
        title: String,
        /// The text.
        text: String,
    },
}

/// A clickable area of the last frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClickTarget {
    /// The area (terminal cells).
    pub area: ratatui::layout::Rect,
    /// What a click does.
    pub action: ClickAction,
}

/// Snapshots and cursor held back in manual mode.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Held {
    /// The external cursor that was not followed.
    pub cursor: Option<CursorInfo>,
    /// The snapshot that was not shown.
    pub snapshot: Option<Snapshot>,
}

/// Everything the TUI knows.
#[derive(Clone, Debug)]
pub struct Model {
    /// Where snapshots come from.
    pub source: Source,
    /// The connection.
    pub connection: Connection,
    /// The cursor of the snapshot shown.
    pub cursor: Option<CursorInfo>,
    /// The snapshot shown.
    pub snapshot: Option<Snapshot>,
    /// How many snapshots were shown (identifies the scene's snapshot).
    pub snapshot_seq: u64,
    /// The file's diagnostics: uri, generation, items.
    pub diagnostics: Option<(String, u64, Vec<Diagnostic>)>,
    /// A server or protocol error shown in the banner.
    pub server_error: Option<String>,
    /// The file the editor closed while it was shown (until the next snapshot): the hint names
    /// it instead of showing a stale view.
    pub closed_file: Option<String>,
    /// Follow the editor's cursor (`F`).
    pub follow: bool,
    /// Whether external cursor moves are being held back (manual mode).
    pub holding: bool,
    /// What manual mode held back.
    pub held: Held,
    /// The display mode.
    pub mode: DisplayMode,
    /// The overlay.
    pub overlay: Option<Overlay>,
    /// Input pane.
    pub show_input: bool,
    /// Output pane.
    pub show_output: bool,
    /// Diagnostics pane.
    pub show_diagnostics: bool,
    /// Times per step.
    pub timing: bool,
    /// The palette.
    pub theme: ThemeKind,
    /// Terminal size (columns, rows).
    pub size: (u16, u16),
    /// Mode 2 state.
    pub tableau: TableauState,
    /// Mode 4 state (its own flip, zoom, camera and selection).
    pub flow: TableauState,
    /// Mode 1 state.
    pub compact: CompactState,
    /// Mode 3 state.
    pub tree: TreeState,
    /// The laid-out scene of the graph mode, when one is shown.
    pub scene: Option<Scene>,
    /// What the scene was built for: (snapshot_seq, mode, params, viewport).
    pub scene_key: Option<SceneKey>,
    /// How many scenes were built (the gates check that drawing and moving the selection do
    /// not rebuild).
    pub scene_builds: u64,
    /// The clickable areas of the last frame.
    pub click_targets: Vec<ClickTarget>,
    /// A short message for the status line.
    pub flash: Option<String>,
    /// False once the user quit.
    pub running: bool,
    /// The client name sent in `Ready`.
    pub client_name: String,
    /// The server followed (attached through the discovery directory).
    pub followed: Option<crate::servers::ServerRow>,
    /// The link's state when it is not following a server (the status bar shows it).
    pub link_note: Option<String>,
    /// What of a newer server this client does not know, each named once.
    pub unknown_seen: std::collections::BTreeSet<oxilean_infoview::protocol::Unknown>,
    /// The protocol version of a server that speaks another one: nothing it sends is shown.
    pub incompatible: Option<u32>,
}

/// What a scene was built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SceneKey {
    /// The snapshot.
    pub snapshot_seq: u64,
    /// The mode.
    pub mode: DisplayMode,
    /// The layout settings.
    pub params: crate::scene::SceneParams,
}

impl Model {
    /// A model for `source` on a terminal of `size`.
    pub fn new(source: Source, size: (u16, u16)) -> Self {
        Self {
            source,
            connection: Connection::Searching {
                attempt: 0,
                last_error: None,
            },
            cursor: None,
            snapshot: None,
            snapshot_seq: 0,
            diagnostics: None,
            server_error: None,
            closed_file: None,
            follow: true,
            holding: false,
            held: Held::default(),
            mode: DisplayMode::default(),
            overlay: None,
            show_input: false,
            show_output: false,
            show_diagnostics: false,
            timing: false,
            theme: ThemeKind::default(),
            size,
            tableau: TableauState::default(),
            flow: TableauState::default(),
            compact: CompactState::default(),
            tree: TreeState::default(),
            scene: None,
            scene_key: None,
            scene_builds: 0,
            click_targets: Vec::new(),
            flash: None,
            running: true,
            client_name: format!("oxilean-tui {}", crate::VERSION),
            followed: None,
            link_note: None,
            unknown_seen: std::collections::BTreeSet::new(),
            incompatible: None,
        }
    }

    /// The file the view is about: the snapshot's, else the connection's.
    pub fn file_uri(&self) -> Option<&str> {
        self.snapshot
            .as_ref()
            .and_then(|s| s.uri.as_deref())
            .or(match &self.connection {
                Connection::Connected { file_uri, .. } | Connection::Lost { file_uri, .. } => {
                    file_uri.as_deref()
                }
                Connection::Searching { .. } => None,
            })
            .or_else(|| self.cursor.as_ref().map(|c| c.uri.as_str()))
    }

    /// Whether the producer is the LSP side channel (goto moves the editor).
    pub fn is_lsp(&self) -> bool {
        matches!(
            self.connection,
            Connection::Connected {
                mode: Mode::Lsp,
                ..
            }
        ) || matches!(self.source, Source::Attach { .. })
    }

    /// The state of the graph the mode draws (mode 4: the data-flow graph's; else the
    /// tableau's).
    pub fn graph(&self) -> &TableauState {
        if self.mode == DisplayMode::DataFlow {
            &self.flow
        } else {
            &self.tableau
        }
    }

    /// The state of the graph the mode draws, to change it.
    pub fn graph_mut(&mut self) -> &mut TableauState {
        if self.mode == DisplayMode::DataFlow {
            &mut self.flow
        } else {
            &mut self.tableau
        }
    }

    /// The data-flow slot of the snapshot's block, if there is a block.
    pub fn data_flow(&self) -> Option<&oxilean_infoview::protocol::DataFlowSlot> {
        Some(&self.snapshot.as_ref()?.block.as_ref()?.data_flow)
    }

    /// The data-flow graph of the snapshot and the node under the cursor, when present.
    pub fn flow_dag(
        &self,
    ) -> Option<(
        &oxilean_infoview::protocol::DataFlowDag,
        oxilean_infoview::protocol::FlowCurrent,
    )> {
        match self.data_flow()? {
            oxilean_infoview::protocol::DataFlowSlot::Present { dag, current } => {
                Some((dag, *current))
            }
            _ => None,
        }
    }

    /// The traced proof of the snapshot's block, if any.
    pub fn traced(
        &self,
    ) -> Option<(
        &oxilean_infoview::protocol::ProofDag,
        &oxilean_infoview::protocol::Current,
    )> {
        match self.snapshot.as_ref()?.block.as_ref()?.proof {
            ProofState::Traced {
                ref dag,
                ref current,
            } => Some((dag, current)),
            // Untraced, Unknown, or a state of a newer protocol crate.
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_cycle_both_ways() {
        let mut m = DisplayMode::Compact;
        for _ in 0..5 {
            m = m.next();
        }
        assert_eq!(m, DisplayMode::Compact);
        assert_eq!(DisplayMode::Compact.prev(), DisplayMode::EffectFlow);
        assert_eq!(DisplayMode::Tableau.next(), DisplayMode::Tree);
        assert_eq!(DisplayMode::default(), DisplayMode::Tableau);
        assert_eq!(DisplayMode::parse("data-flow"), Some(DisplayMode::DataFlow));
        assert_eq!(DisplayMode::parse("3"), Some(DisplayMode::Tree));
        assert_eq!(DisplayMode::parse("x"), None);
    }
}
