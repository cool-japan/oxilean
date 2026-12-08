//! The update function: `update(&mut Model, Msg) -> Vec<Effect>`. Pure apart from the model:
//! everything the outside world must do (send, move the cursor, copy, quit) is returned as an
//! [`Effect`].
//!
//! # Follow and manual
//!
//! In follow mode (the default, `F` toggles) every cursor and snapshot from the server is
//! shown. In manual mode a cursor move from outside the TUI (the editor, an editor request, the
//! command line, the cursor file) is held back together with every snapshot that follows it,
//! until the TUI itself moves the cursor (a key, a click, a `SetCursor`) or follow mode is
//! switched on again, which shows what was held. Snapshots after a re-elaboration at the TUI's
//! own cursor are always shown.

pub mod graph;

use crate::keys::{self, Action};
use crate::message::{Effect, LinkEvent, Msg};
use crate::model::{ClickAction, Connection, CursorInfo, DisplayMode, Model, Overlay};
use crate::scene::content::RowKind;
use crate::scene::nav::Direction;
use crate::state::{self, current_rows, selectable};
use crate::text;
use oxilean_infoview::protocol::{
    ClientMessage, CursorSource, DeclStatus, NodeKind, Position, ServerMessage, Snapshot,
    PROTOCOL_VERSION,
};
use oxilean_infoview::transport::ClientEvent;
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};

/// Applies `msg` to `model`; returns what the runner must do.
pub fn update(model: &mut Model, msg: Msg) -> Vec<Effect> {
    let mut effects = Vec::new();
    match msg {
        Msg::Key(key) => {
            if keys::is_interrupt(&key) {
                model.running = false;
                effects.push(Effect::Quit);
            } else {
                let tables: Vec<&[keys::Binding]> = match model.overlay {
                    Some(Overlay::Outline { .. }) => vec![keys::OUTLINE],
                    Some(Overlay::Servers { .. }) => vec![keys::SERVERS],
                    _ => keys::tables_for(model.mode).to_vec(),
                };
                if let Some(action) = keys::lookup(&tables, &key) {
                    apply_action(model, action, &mut effects);
                }
            }
        }
        Msg::Mouse(mouse) => on_mouse(model, mouse, &mut effects),
        Msg::Resize(w, h) => {
            model.size = (w, h);
        }
        Msg::Server(event) => on_server(model, event, &mut effects),
        Msg::Link(LinkEvent::Waiting { attempt, text }) => {
            if let Connection::Searching {
                attempt: a,
                last_error,
            } = &mut model.connection
            {
                *a = attempt;
                *last_error = Some(text.clone());
            }
            if let Connection::Lost { attempt: a, .. } = &mut model.connection {
                *a = attempt;
            }
            if model.link_note.as_deref() != Some(text.as_str()) {
                // News of the link: an older flash would hide it.
                model.flash = None;
            }
            model.link_note = Some(text);
        }
        Msg::Link(LinkEvent::Servers {
            rows,
            why,
            requested,
        }) => on_servers(model, rows, why, requested),
        Msg::Link(LinkEvent::Following(row)) => {
            // Another server: its view replaces the old one. After a lost connection, a new
            // server of the same workspace keeps the last view until it sends its own (the
            // reconnect case); one of another workspace does not.
            let switched = model.followed.as_ref().is_some_and(|f| {
                f.instance != row.instance
                    && (matches!(model.connection, Connection::Connected { .. })
                        || !oxilean_infoview::transport::discovery::same_workspace(
                            &f.workspace_folders,
                            &row.workspace_folders,
                        ))
            });
            if switched {
                // Another server now: nothing of the previous one stays on screen.
                model.snapshot = None;
                model.snapshot_seq += 1;
                model.cursor = None;
                model.diagnostics = None;
                model.holding = false;
                model.held = Default::default();
                model.closed_file = None;
                model.connection = Connection::Searching {
                    attempt: 0,
                    last_error: None,
                };
            }
            model.link_note = None;
            model.flash = Some(format!(
                "following pid {} · {}",
                row.pid(),
                row.workspace_label()
            ));
            if matches!(model.overlay, Some(Overlay::Servers { .. })) {
                model.overlay = None;
            }
            model.followed = Some(row);
        }
        Msg::Link(LinkEvent::Searching { attempt, error }) => match &mut model.connection {
            Connection::Connected { .. } => {}
            Connection::Lost {
                attempt: a, reason, ..
            } => {
                *a = attempt;
                if let Some(e) = error {
                    *reason = e;
                }
            }
            Connection::Searching {
                attempt: a,
                last_error,
            } => {
                *a = attempt;
                *last_error = error;
            }
        },
        Msg::Note(text) => model.flash = Some(text),
        Msg::Stop(text) => {
            model.flash = Some(text);
            model.running = false;
            return vec![Effect::Quit];
        }
    }
    let rebuilt = graph::ensure_scene(model);
    if !rebuilt {
        graph::clamp_camera(model);
    }
    effects
}

/// The live servers from the link: the selector opens (or is refreshed) when the rules found no
/// unique server or the user asked; an unrequested list never reopens a selector the user
/// closed with the same rows.
fn on_servers(
    model: &mut Model,
    rows: Vec<crate::servers::ServerRow>,
    why: String,
    requested: bool,
) {
    let highlighted = match &model.overlay {
        Some(Overlay::Servers {
            rows: old,
            highlighted,
            ..
        }) => old
            .get(*highlighted)
            .and_then(|r| rows.iter().position(|n| n.instance == r.instance))
            .unwrap_or(0),
        _ => model
            .followed
            .as_ref()
            .and_then(|f| rows.iter().position(|n| n.instance == f.instance))
            .unwrap_or(0),
    };
    let open = matches!(model.overlay, Some(Overlay::Servers { .. }));
    if requested || open || model.overlay.is_none() {
        model.overlay = Some(Overlay::Servers {
            rows,
            highlighted,
            why: why.clone(),
        });
    }
    if !requested {
        let note = format!("{why} · s: choose a server");
        if model.link_note.as_deref() != Some(note.as_str()) {
            model.flash = None;
        }
        model.link_note = Some(note);
    }
}

fn on_server(model: &mut Model, event: ClientEvent, effects: &mut Vec<Effect>) {
    match event {
        ClientEvent::Unknown(u) => {
            if model.unknown_seen.insert(u.clone()) {
                model.flash = Some(format!("newer server: {}", u.describe()));
            }
        }
        ClientEvent::Message(m) if model.incompatible.is_some() => {
            // A server of another protocol version: its messages may mean something else, so
            // nothing is shown but its errors (and a new `connected`).
            match m {
                ServerMessage::Error { message } => model.server_error = Some(message),
                m @ ServerMessage::Connected { .. } => on_message(model, m, effects),
                _ => {}
            }
        }
        ClientEvent::Message(m) => on_message(model, m, effects),
        ClientEvent::Malformed(e) => {
            model.server_error = Some(format!("a line from the server is not a message: {e}"));
        }
        ClientEvent::Disconnected => {
            let file_uri = model.file_uri().map(str::to_string);
            model.connection = Connection::Lost {
                reason: "the server closed the connection".to_string(),
                attempt: 0,
                file_uri,
            };
        }
    }
}

fn is_external(source: CursorSource) -> bool {
    matches!(
        source,
        CursorSource::Editor
            | CursorSource::EditorRequest
            | CursorSource::CommandLine
            | CursorSource::CursorFile
    )
}

fn on_message(model: &mut Model, message: ServerMessage, effects: &mut Vec<Effect>) {
    match message {
        ServerMessage::Connected {
            protocol_version,
            server,
            file_uri,
            editor,
            mode,
            ..
        } => {
            // On TCP a second, full `Connected` answers the `ready` with the secret: it names
            // the session but needs no second `ready` (that would replay everything again).
            let first = !matches!(model.connection, Connection::Connected { .. });
            model.connection = Connection::Connected {
                server,
                mode,
                file_uri,
                editor,
            };
            model.link_note = None;
            model.incompatible = (protocol_version != PROTOCOL_VERSION).then_some(protocol_version);
            model.server_error = model.incompatible.map(|v| {
                format!(
                    "the server speaks protocol version {v}; this oxilean-tui speaks version {PROTOCOL_VERSION}: nothing it sends is shown (use an oxilean-tui of the same release)"
                )
            });
            // The link puts the secret of the server's record into it (on TCP).
            if first {
                effects.push(Effect::Send(ClientMessage::Ready {
                    protocol_version: Some(PROTOCOL_VERSION),
                    client: Some(model.client_name.clone()),
                    secret: None,
                }));
            }
        }
        ServerMessage::Cursor {
            uri,
            position,
            source,
        } => {
            let info = CursorInfo {
                uri,
                position,
                source,
            };
            if !model.follow && is_external(source) {
                model.holding = true;
                model.held.cursor = Some(info);
            } else {
                model.holding = false;
                model.held = Default::default();
                // Diagnostics of the file the cursor left are not this file's.
                if model.diagnostics.as_ref().is_some_and(|d| d.0 != info.uri) {
                    model.diagnostics = None;
                }
                model.cursor = Some(info);
            }
        }
        ServerMessage::Snapshot(snapshot) => {
            if model.holding {
                let held_file = model
                    .held
                    .cursor
                    .as_ref()
                    .or(model.cursor.as_ref())
                    .map(|c| c.uri.clone());
                if of_file(snapshot.uri.as_deref(), held_file.as_deref()) {
                    model.held.snapshot = Some(*snapshot);
                }
            } else if of_file(snapshot.uri.as_deref(), cursor_file(model)) {
                show_snapshot(model, *snapshot);
            }
        }
        ServerMessage::Diagnostics {
            uri,
            generation,
            items,
        } if of_file(Some(&uri), cursor_file(model)) => {
            model.diagnostics = Some((uri, generation, items));
        }
        ServerMessage::Error { message } => model.server_error = Some(message),
        ServerMessage::FileClosed { uri } => close_file(model, uri),
        ServerMessage::FileFocused { uri } if model.follow => {
            model.flash = Some(format!("the editor shows {}", text::file_name_of_uri(&uri)));
            if let Connection::Connected { file_uri, .. } = &mut model.connection {
                *file_uri = Some(uri);
            }
        }
        // Diagnostics of another file, a focus change while not following, and a message of a
        // newer protocol crate: ignored (an unknown message type on the wire is reported by the
        // decoder).
        _ => {}
    }
}

/// The file of the cursor shown (`None` before the first cursor).
fn cursor_file(model: &Model) -> Option<&str> {
    model.cursor.as_ref().map(|c| c.uri.as_str())
}

/// Whether a message about `uri` belongs to the file `shown` (the cursor's): a message of
/// another file is never shown at this cursor. Without a cursor (or a message without a file)
/// it is shown.
fn of_file(uri: Option<&str>, shown: Option<&str>) -> bool {
    if crate::faults::active(crate::faults::TuiFault::ShowOtherFile) {
        return true;
    }
    match (uri, shown) {
        (Some(u), Some(s)) => u == s,
        _ => true,
    }
}

/// The editor closed `uri`. When it is the file shown (or held back in manual mode), its
/// snapshot, cursor and diagnostics are dropped and the hint names the closed file; another
/// file's close changes nothing on screen.
fn close_file(model: &mut Model, uri: String) {
    if crate::faults::active(crate::faults::TuiFault::KeepClosedFile) {
        return;
    }
    let names = |u: Option<&str>| u == Some(uri.as_str());
    if let Connection::Connected { file_uri, .. } = &mut model.connection {
        if names(file_uri.as_deref()) {
            *file_uri = None;
        }
    }
    if names(model.held.cursor.as_ref().map(|c| c.uri.as_str()))
        || names(model.held.snapshot.as_ref().and_then(|s| s.uri.as_deref()))
    {
        model.holding = false;
        model.held = Default::default();
    }
    if names(model.diagnostics.as_ref().map(|d| d.0.as_str())) {
        model.diagnostics = None;
    }
    let shown = names(model.snapshot.as_ref().and_then(|s| s.uri.as_deref()))
        || names(model.cursor.as_ref().map(|c| c.uri.as_str()));
    if shown {
        model.snapshot = None;
        model.snapshot_seq += 1;
        model.cursor = None;
        model.overlay = None;
        model.tableau.selection = None;
        model.compact.selected = 0;
        model.tree.selected = 0;
        model.flash = None;
        model.closed_file = Some(uri);
    }
}

/// The identity of what the selection refers to: same declaration, same steps, same current
/// step. A new snapshot with the same identity keeps the selection.
fn identity(s: &Snapshot) -> Option<(usize, Option<String>, usize, Option<usize>)> {
    let block = s.block.as_ref()?;
    let (n, current) = match &block.proof {
        oxilean_infoview::protocol::ProofState::Traced { dag, current } => {
            (dag.nodes.len(), current.node)
        }
        // Untraced, Unknown, or a state of a newer protocol crate.
        _ => (0, None),
    };
    Some((block.decl, block.name.clone(), n, current))
}

/// Shows `snapshot`: the scene is rebuilt (by `ensure_scene`), the selections are kept only
/// when the snapshot has the same identity.
pub fn show_snapshot(model: &mut Model, snapshot: Snapshot) {
    let same = model
        .snapshot
        .as_ref()
        .and_then(identity)
        .is_some_and(|old| identity(&snapshot) == Some(old));
    let flow_key = |s: &Snapshot| {
        s.block.as_ref().and_then(|b| match &b.data_flow {
            oxilean_infoview::protocol::DataFlowSlot::Present { dag, .. } => {
                Some((b.decl, dag.range, dag.nodes.len()))
            }
            _ => None,
        })
    };
    if model.snapshot.as_ref().and_then(flow_key) != flow_key(&snapshot) {
        model.flow.selection = None;
    }
    if !same {
        model.tableau.selection = None;
        model.compact.selected = 0;
        model.tree.selected = 0;
    }
    // A new view supersedes an error about the previous one, and a closed file.
    model.server_error = None;
    model.closed_file = None;
    if model.cursor.is_none() {
        if let Some(uri) = &snapshot.uri {
            model.cursor = Some(CursorInfo {
                uri: uri.clone(),
                position: snapshot.position,
                source: CursorSource::Client,
            });
        }
    }
    model.snapshot = Some(snapshot);
    model.snapshot_seq += 1;
}

fn toggle_overlay(model: &mut Model, overlay: Overlay) {
    if model.overlay.as_ref() == Some(&overlay) {
        model.overlay = None;
    } else {
        model.overlay = Some(overlay);
    }
}

fn move_cursor(
    model: &mut Model,
    position: Position,
    source: CursorSource,
    effects: &mut Vec<Effect>,
) {
    let Some(uri) = model.file_uri().map(str::to_string) else {
        model.flash = Some("no file yet".to_string());
        return;
    };
    // The TUI moves the cursor itself: stop holding back the editor's moves.
    model.holding = false;
    model.held = Default::default();
    effects.push(Effect::MoveCursor {
        uri,
        position,
        source,
    });
}

/// The start positions of the drawn steps of the shown declaration (no `by` blocks, nothing
/// [`crate::scene::units::hidden`]), in source order, without repeats.
fn step_starts(model: &Model) -> Vec<Position> {
    let mut starts: Vec<Position> = model
        .traced()
        .map(|(dag, _)| {
            // The drawn steps only (`n` / `N` never stop on a `by` token, a `·`, a `;`).
            dag.nodes
                .iter()
                .filter(|n| n.kind != NodeKind::Block)
                .filter(|n| !crate::scene::units::hidden(dag, n.id))
                .map(|n| n.range.start)
                .collect()
        })
        .unwrap_or_default();
    starts.sort_by_key(|p| (p.line, p.character));
    starts.dedup_by_key(|p| (p.line, p.character));
    starts
}

fn decl_starts(model: &Model) -> Vec<Position> {
    model
        .snapshot
        .as_ref()
        .map(|s| {
            s.outline
                .iter()
                .filter(|e| e.status != DeclStatus::NoDeclaration)
                .map(|e| e.range.start)
                .collect()
        })
        .unwrap_or_default()
}

fn cursor_key(model: &Model) -> (u32, u32) {
    model
        .snapshot
        .as_ref()
        .map(|s| (s.position.line, s.position.character))
        .or_else(|| {
            model
                .cursor
                .as_ref()
                .map(|c| (c.position.line, c.position.character))
        })
        .unwrap_or((0, 0))
}

fn next_after(starts: &[Position], at: (u32, u32)) -> Option<Position> {
    starts.iter().find(|p| (p.line, p.character) > at).copied()
}

fn last_before(starts: &[Position], at: (u32, u32)) -> Option<Position> {
    starts
        .iter()
        .rev()
        .find(|p| (p.line, p.character) < at)
        .copied()
}

/// Where goto goes: the selected row's step (mode 4: node), else the current one; `None`
/// sends the cursor's own position.
pub fn goto_target(model: &Model) -> Option<Position> {
    if model.mode == DisplayMode::DataFlow {
        let (dag, current) = model.flow_dag()?;
        let node = model.flow.selection.map(|s| s.node).or(current.node)?;
        return dag.node(node).map(|n| n.range.start);
    }
    let (dag, current) = model.traced()?;
    let node = if model.mode == DisplayMode::Tableau {
        model.tableau.selection.map(|s| s.node).or(current.node)
    } else {
        current.node
    };
    node.and_then(|n| dag.nodes.get(n)).map(|n| n.range.start)
}

fn list_rows_len(model: &Model) -> usize {
    selectable(&current_rows(model)).len()
}

fn selected_list_row(model: &Model) -> Option<state::StateRow> {
    let rows = current_rows(model);
    let sel = selectable(&rows);
    let index = match model.mode {
        DisplayMode::Tree => model.tree.selected,
        _ => model.compact.selected,
    };
    sel.get(index).and_then(|i| rows.get(*i)).cloned()
}

/// The text `y` copies now.
pub fn copy_text(model: &Model) -> Option<String> {
    match model.mode {
        DisplayMode::Tableau | DisplayMode::DataFlow => model
            .graph()
            .selection
            .and_then(|s| model.scene.as_ref()?.copy_text(s)),
        DisplayMode::Compact | DisplayMode::Tree => selected_list_row(model).map(|r| r.copy),
        // Mode 5 has no rows: `y` copies the slot's message.
        DisplayMode::EffectFlow => crate::view::flow::effect_lines(model)
            .map(|(_, lines)| crate::view::flow::plain_text(&lines)),
    }
    .or_else(|| model.server_error.clone())
}

/// The full message of the selected error, if an error is selected.
fn selected_error(model: &Model) -> Option<String> {
    match model.mode {
        DisplayMode::Tableau | DisplayMode::DataFlow => {
            let sel = model.graph().selection?;
            if matches!(sel.row, RowKind::Error(_)) {
                model.scene.as_ref()?.copy_text(sel)
            } else {
                None
            }
        }
        DisplayMode::Compact | DisplayMode::Tree => selected_list_row(model)
            .filter(|r| r.kind == state::ItemKind::Error)
            .map(|r| r.copy),
        DisplayMode::EffectFlow => None,
    }
    .or_else(|| model.server_error.clone())
}

fn step_selection(model: &mut Model, delta: i64) {
    let len = list_rows_len(model);
    if len == 0 {
        return;
    }
    let sel = match model.mode {
        DisplayMode::Tree => &mut model.tree.selected,
        _ => &mut model.compact.selected,
    };
    let max = i64::try_from(len - 1).unwrap_or(0);
    let now = i64::try_from(*sel).unwrap_or(0);
    *sel = usize::try_from((now + delta).clamp(0, max)).unwrap_or(0);
}

fn outline_len(model: &Model) -> usize {
    model.snapshot.as_ref().map_or(0, |s| s.outline.len())
}

fn pick_outline(model: &mut Model, index: usize, effects: &mut Vec<Effect>) {
    let target = model
        .snapshot
        .as_ref()
        .and_then(|s| s.outline.get(index))
        .map(|e| e.selection.map_or(e.range.start, |sel| sel.start));
    model.overlay = None;
    if let Some(position) = target {
        let source = if model.is_lsp() {
            CursorSource::Client
        } else {
            CursorSource::Keyboard
        };
        move_cursor(model, position, source, effects);
    }
}

fn apply_action(model: &mut Model, action: Action, effects: &mut Vec<Effect>) {
    model.flash = None;
    match action {
        Action::Quit => {
            model.running = false;
            effects.push(Effect::Quit);
        }
        Action::Close => {
            if model.overlay.is_some() {
                model.overlay = None;
            } else {
                model.server_error = None;
            }
        }
        Action::Help => toggle_overlay(model, Overlay::Help),
        Action::Legend => toggle_overlay(model, Overlay::Legend),
        Action::Outline => {
            let current = model
                .snapshot
                .as_ref()
                .and_then(|s| s.block.as_ref().map(|b| b.decl))
                .unwrap_or(0);
            toggle_overlay(
                model,
                Overlay::Outline {
                    highlighted: current,
                },
            );
        }
        Action::NextMode => model.mode = model.mode.next(),
        Action::PrevMode => model.mode = model.mode.prev(),
        Action::Mode(m) => model.mode = m,
        Action::ToggleInput => model.show_input = !model.show_input,
        Action::ToggleOutput => model.show_output = !model.show_output,
        Action::ToggleDiagnostics => model.show_diagnostics = !model.show_diagnostics,
        Action::ToggleTiming => model.timing = !model.timing,
        Action::ToggleTheme => model.theme = model.theme.toggled(),
        Action::ToggleFollow => {
            model.follow = !model.follow;
            if model.follow {
                let held = std::mem::take(&mut model.held);
                model.holding = false;
                if let Some(c) = held.cursor {
                    model.cursor = Some(c);
                }
                if let Some(s) = held.snapshot {
                    show_snapshot(model, s);
                }
            }
            model.flash = Some(
                if model.follow {
                    "following the cursor"
                } else {
                    "manual: the view stays"
                }
                .to_string(),
            );
        }
        Action::Goto => {
            let target = goto_target(model).or_else(|| model.cursor.as_ref().map(|c| c.position));
            match (target, model.file_uri().map(str::to_string)) {
                (Some(position), Some(uri)) => {
                    if model.is_lsp() {
                        effects.push(Effect::Send(ClientMessage::Navigate { uri, position }));
                        model.flash = Some(format!(
                            "goto {}:{}",
                            position.line + 1,
                            position.character + 1
                        ));
                    } else {
                        move_cursor(model, position, CursorSource::Keyboard, effects);
                    }
                }
                _ => model.flash = Some("nothing to go to".to_string()),
            }
        }
        Action::Copy => match copy_text(model) {
            Some(t) => {
                model.flash = Some(format!(
                    "copied: {}",
                    text::truncate(&text::collapse_whitespace(&t), 40)
                ));
                effects.push(Effect::Copy(t));
            }
            None => model.flash = Some("nothing selected to copy".to_string()),
        },
        Action::ShowError => match selected_error(model) {
            Some(text) => {
                model.overlay = Some(Overlay::Message {
                    title: "Error".to_string(),
                    text,
                })
            }
            None => model.flash = Some("no error selected".to_string()),
        },
        Action::NextStep | Action::PrevStep | Action::NextDecl | Action::PrevDecl => {
            let at = cursor_key(model);
            let target = match action {
                Action::NextStep => next_after(&step_starts(model), at)
                    .or_else(|| next_after(&decl_starts(model), at)),
                Action::PrevStep => last_before(&step_starts(model), at)
                    .or_else(|| last_before(&decl_starts(model), at)),
                Action::NextDecl => next_after(&decl_starts(model), at),
                _ => last_before(&decl_starts(model), at),
            };
            match target {
                Some(p) => move_cursor(model, p, CursorSource::Keyboard, effects),
                None => model.flash = Some("no further step or declaration".to_string()),
            }
        }
        Action::LineDown | Action::LineUp => {
            let (line, character) = cursor_key(model);
            let line = if action == Action::LineDown {
                line.saturating_add(1)
            } else {
                line.saturating_sub(1)
            };
            move_cursor(
                model,
                Position::lsp(line, character),
                CursorSource::Keyboard,
                effects,
            );
        }
        Action::NavLeft => graph::navigate(model, Direction::Left),
        Action::NavRight => graph::navigate(model, Direction::Right),
        Action::NavUp => graph::navigate(model, Direction::Up),
        Action::NavDown => graph::navigate(model, Direction::Down),
        Action::Flip => {
            let g = model.graph_mut();
            g.flip = !g.flip;
        }
        Action::ZoomIn => {
            let g = model.graph_mut();
            g.zoom = g.zoom.zoom_in();
        }
        Action::ZoomOut => {
            let g = model.graph_mut();
            g.zoom = g.zoom.zoom_out();
        }
        Action::ScrollLeft => graph::scroll(model, -8, 0),
        Action::ScrollRight => graph::scroll(model, 8, 0),
        Action::ScrollUp => graph::scroll(model, 0, -4),
        Action::ScrollDown => graph::scroll(model, 0, 4),
        Action::Recenter => graph::center_on_selection(model),
        Action::ToggleBefore => model.compact.show_before = !model.compact.show_before,
        Action::ToggleAfter => model.compact.show_after = !model.compact.show_after,
        Action::SelectNext => step_selection(model, 1),
        Action::SelectPrev => step_selection(model, -1),
        Action::SidebarLeft => {
            model.tree.sidebar_scroll = model.tree.sidebar_scroll.saturating_sub(4)
        }
        Action::SidebarRight => {
            model.tree.sidebar_scroll = model.tree.sidebar_scroll.saturating_add(4)
        }
        Action::Servers => {
            if matches!(model.overlay, Some(Overlay::Servers { .. })) {
                model.overlay = None;
            } else if matches!(model.source, crate::model::Source::Attach { .. }) {
                model.flash = Some("looking for language servers…".to_string());
                effects.push(Effect::ListServers);
            } else {
                model.flash =
                    Some("standalone: this oxilean-tui elaborates the file itself".to_string());
            }
        }
        Action::ListUp | Action::ListDown
            if matches!(model.overlay, Some(Overlay::Servers { .. })) =>
        {
            if let Some(Overlay::Servers {
                rows, highlighted, ..
            }) = &mut model.overlay
            {
                *highlighted = if action == Action::ListUp {
                    highlighted.saturating_sub(1)
                } else {
                    (*highlighted + 1).min(rows.len().saturating_sub(1))
                };
            }
        }
        Action::ListPick if matches!(model.overlay, Some(Overlay::Servers { .. })) => {
            if let Some(Overlay::Servers {
                rows, highlighted, ..
            }) = &model.overlay
            {
                if let Some(row) = rows.get(*highlighted) {
                    effects.push(Effect::PickServer(row.instance));
                    model.flash = Some(format!("switching to pid {}…", row.pid()));
                }
            }
            model.overlay = None;
        }
        Action::ListUp | Action::ListDown => {
            let len = outline_len(model);
            if let Some(Overlay::Outline { highlighted }) = &mut model.overlay {
                *highlighted = if action == Action::ListUp {
                    highlighted.saturating_sub(1)
                } else {
                    (*highlighted + 1).min(len.saturating_sub(1))
                };
            }
        }
        Action::ListPick => {
            if let Some(Overlay::Outline { highlighted }) = model.overlay {
                pick_outline(model, highlighted, effects);
            }
        }
    }
    if matches!(
        action,
        Action::Mode(_) | Action::NextMode | Action::PrevMode
    ) {
        model.flash = Some(format!(
            "mode {}: {}",
            model.mode.number(),
            model.mode.name()
        ));
    }
}

fn on_mouse(
    model: &mut Model,
    mouse: ratatui::crossterm::event::MouseEvent,
    effects: &mut Vec<Effect>,
) {
    let shift = mouse.modifiers.contains(KeyModifiers::SHIFT);
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            let hit = model
                .click_targets
                .iter()
                .rev()
                .find(|t| {
                    let a = t.area;
                    mouse.column >= a.x
                        && mouse.column < a.x + a.width
                        && mouse.row >= a.y
                        && mouse.row < a.y + a.height
                })
                .map(|t| t.action.clone());
            if let Some(action) = hit {
                on_click(model, action, effects);
            }
        }
        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
            let down = mouse.kind == MouseEventKind::ScrollDown;
            if let Some(Overlay::Outline { .. } | Overlay::Servers { .. }) = model.overlay {
                let action = if down {
                    Action::ListDown
                } else {
                    Action::ListUp
                };
                apply_action(model, action, effects);
            } else if model.mode.is_graph() {
                let d = if down { 3 } else { -3 };
                if shift {
                    graph::scroll(model, d * 2, 0);
                } else {
                    graph::scroll(model, 0, d);
                }
            } else {
                step_selection(model, if down { 1 } else { -1 });
            }
        }
        MouseEventKind::ScrollLeft => graph::scroll(model, -6, 0),
        MouseEventKind::ScrollRight => graph::scroll(model, 6, 0),
        _ => {}
    }
}

fn on_click(model: &mut Model, action: ClickAction, effects: &mut Vec<Effect>) {
    match action {
        ClickAction::SelectRow(row) => {
            model.graph_mut().selection = Some(row);
            if matches!(row.row, RowKind::Error(_)) {
                if let Some(text) = model.scene.as_ref().and_then(|s| s.copy_text(row)) {
                    model.overlay = Some(Overlay::Message {
                        title: "Error".to_string(),
                        text,
                    });
                }
            }
        }
        ClickAction::SelectItem(i) => match model.mode {
            DisplayMode::Tree => model.tree.selected = i,
            _ => model.compact.selected = i,
        },
        ClickAction::MoveCursor(p) => move_cursor(model, p, CursorSource::Mouse, effects),
        ClickAction::PickOutline(i) => pick_outline(model, i, effects),
        ClickAction::PickServer(instance) => {
            effects.push(Effect::PickServer(instance));
            model.overlay = None;
        }
        ClickAction::ShowMessage { title, text } => {
            model.overlay = Some(Overlay::Message { title, text })
        }
    }
}

#[cfg(test)]
mod tests;
