//! Gate G-f, the update: keys, follow / manual, reconnect, `Navigate` vs a local cursor move,
//! `Ready` on every connect, and the layout built once per snapshot (not per key or frame).

mod data_gate;
mod support;

use oxilean_infoview::protocol::{
    ClientMessage, CursorSource, Mode, Position, ServerInfo, ServerMessage,
};
use oxilean_infoview::transport::ClientEvent;
use oxilean_tui::message::{Effect, LinkEvent, Msg};
use oxilean_tui::model::{Connection, DisplayMode, Model, Overlay, Source};
use oxilean_tui::update::update;
use support::{feed, key, load_stream, model, model_at, press, render, up_to_snapshot};

fn server(m: &mut Model, message: ServerMessage) -> Vec<Effect> {
    update(m, Msg::Server(ClientEvent::Message(message)))
}

fn connected(mode: Mode) -> ServerMessage {
    ServerMessage::Connected {
        protocol_version: oxilean_infoview::PROTOCOL_VERSION,
        server: ServerInfo::new("oxilean-lsp".to_string(), "test".to_string()),
        file_uri: Some("file:///fixtures/s10_fail_mid.lean".to_string()),
        editor: Some("vscode".to_string()),
        mode,
        instance: None,
        workspace_folders: Vec::new(),
    }
}

fn attach_model() -> Model {
    Model::new(
        Source::Attach {
            endpoint: "127.0.0.1:1".to_string(),
        },
        (140, 45),
    )
}

fn snapshots(name: &str) -> Vec<ServerMessage> {
    load_stream(name)
        .into_iter()
        .filter(|m| matches!(m, ServerMessage::Snapshot(_)))
        .collect()
}

#[test]
fn connected_answers_ready_every_time() {
    let mut m = attach_model();
    let e = server(&mut m, connected(Mode::Lsp));
    assert!(
        e.iter().any(|e| matches!(e, Effect::Send(ClientMessage::Ready { protocol_version, .. }) if *protocol_version == Some(oxilean_infoview::PROTOCOL_VERSION))),
        "{e:?}"
    );
    assert!(matches!(m.connection, Connection::Connected { .. }));
    // Lost, then searching, then a new connection: Ready again.
    update(&mut m, Msg::Server(ClientEvent::Disconnected));
    assert!(matches!(m.connection, Connection::Lost { .. }));
    update(
        &mut m,
        Msg::Link(LinkEvent::Searching {
            attempt: 1,
            error: Some("refused".to_string()),
        }),
    );
    let e = server(&mut m, connected(Mode::Lsp));
    assert!(e
        .iter()
        .any(|e| matches!(e, Effect::Send(ClientMessage::Ready { .. }))));
    assert!(matches!(m.connection, Connection::Connected { .. }));
}

#[test]
fn a_protocol_version_mismatch_is_shown() {
    let mut m = attach_model();
    let mut c = connected(Mode::Lsp);
    if let ServerMessage::Connected {
        protocol_version, ..
    } = &mut c
    {
        *protocol_version += 1;
    }
    server(&mut m, c);
    assert!(
        m.server_error
            .as_deref()
            .is_some_and(|e| e.contains("protocol")),
        "{:?}",
        m.server_error
    );
}

#[test]
fn a_lost_connection_keeps_the_last_view() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    let seq = m.snapshot_seq;
    update(&mut m, Msg::Server(ClientEvent::Disconnected));
    assert!(matches!(m.connection, Connection::Lost { .. }));
    assert!(m.snapshot.is_some());
    assert_eq!(m.snapshot_seq, seq);
}

/// The editor closes the file shown: no stale goals, the hint names the closed file, the
/// diagnostics go; a close of another file changes nothing; the next snapshot clears the note.
fn closed_file_violations() -> Vec<String> {
    let mut out = Vec::new();
    let mut m = attach_model();
    server(&mut m, connected(Mode::Lsp));
    let stream = load_stream("fail_mid");
    let first_snapshot = stream
        .iter()
        .position(|x| matches!(x, ServerMessage::Snapshot(_)))
        .unwrap_or(stream.len());
    feed(&mut m, &stream[1..=first_snapshot.min(stream.len() - 1)]);
    if m.snapshot.is_none() {
        out.push("no snapshot to start from".to_string());
        return out;
    }
    server(
        &mut m,
        ServerMessage::FileClosed {
            uri: "file:///fixtures/other.lean".to_string(),
        },
    );
    if m.snapshot.is_none() {
        out.push("closing another file dropped the view".to_string());
    }
    server(
        &mut m,
        ServerMessage::FileClosed {
            uri: "file:///fixtures/s10_fail_mid.lean".to_string(),
        },
    );
    if m.snapshot.is_some() || m.cursor.is_some() || m.diagnostics.is_some() {
        out.push("the closed file is still shown".to_string());
    }
    if m.server_error.is_some() {
        out.push(format!(
            "a close is shown as an error: {:?}",
            m.server_error
        ));
    }
    let text = support::buffer_text(&render(&mut m)).join("\n");
    if !text.contains("The editor closed s10_fail_mid.lean") {
        out.push(format!("the hint does not name the closed file:\n{text}"));
    }
    if text.contains("Type mismatch") {
        out.push("a stale diagnostic is drawn".to_string());
    }
    let again = snapshots("fail_mid").remove(1);
    server(&mut m, again);
    if m.closed_file.is_some() || m.snapshot.is_none() {
        out.push("the next snapshot does not replace the closed note".to_string());
    }
    out
}

#[test]
fn a_closed_file_is_no_longer_shown() {
    if crate::data_gate::absent() {
        return;
    }
    let out = closed_file_violations();
    assert!(out.is_empty(), "{}", out.join("\n"));
}

#[test]
fn a_closed_file_is_no_longer_shown_catches_the_planted_fault() {
    let out = oxilean_tui::faults::with_fault(
        oxilean_tui::faults::TuiFault::KeepClosedFile,
        closed_file_violations,
    );
    assert!(
        out.iter().any(|v| v.contains("still shown")),
        "the planted fault was not caught: {out:?}"
    );
}

#[test]
fn malformed_lines_become_a_visible_error() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    update(
        &mut m,
        Msg::Server(ClientEvent::Malformed("{oops".to_string())),
    );
    assert!(m.server_error.is_some());
    // The next snapshot clears it.
    let next = snapshots("fail_mid").remove(1);
    server(&mut m, next);
    assert!(m.server_error.is_none());
}

#[test]
fn quit_keys() {
    if crate::data_gate::absent() {
        return;
    }
    for k in ["q", "C-c"] {
        let mut m = model_at("fail_mid", 1);
        let e = press(&mut m, &[k]);
        assert!(!m.running, "{k}");
        assert!(e.contains(&Effect::Quit), "{k}: {e:?}");
    }
    // Esc closes an overlay first, and does not quit.
    let mut m = model_at("fail_mid", 1);
    press(&mut m, &["?"]);
    assert_eq!(m.overlay, Some(Overlay::Help));
    press(&mut m, &["Esc"]);
    assert_eq!(m.overlay, None);
    assert!(m.running);
    // Ctrl-C quits even with an overlay open.
    press(&mut m, &["L", "C-c"]);
    assert!(!m.running);
}

#[test]
fn mode_keys() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    assert_eq!(m.mode, DisplayMode::Tableau, "the default mode");
    press(&mut m, &["1"]);
    assert_eq!(m.mode, DisplayMode::Compact);
    press(&mut m, &["]"]);
    assert_eq!(m.mode, DisplayMode::Tableau);
    press(&mut m, &["]", "]", "]"]);
    assert_eq!(m.mode, DisplayMode::EffectFlow);
    press(&mut m, &["]"]);
    assert_eq!(m.mode, DisplayMode::Compact, "wraps around");
    press(&mut m, &["["]);
    assert_eq!(m.mode, DisplayMode::EffectFlow);
}

#[test]
fn toggles() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    press(&mut m, &["i", "o", "d", "m", "T", "F"]);
    assert!(m.show_input && m.show_output && m.show_diagnostics && m.timing);
    assert!(!m.follow);
    press(&mut m, &["i", "o", "d", "m", "T", "F"]);
    assert!(!m.show_input && !m.show_output && !m.show_diagnostics && !m.timing);
    assert!(m.follow);
}

#[test]
fn manual_mode_holds_editor_moves_and_follow_releases_them() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    let shown = m.snapshot.clone();
    press(&mut m, &["F"]);
    let msgs = load_stream("fail_mid");
    // The editor moves to the second position: cursor and snapshot are held.
    let (cursor, snap) = (msgs[4].clone(), msgs[5].clone());
    let ServerMessage::Cursor { uri, position, .. } = cursor else {
        panic!("stream layout: {cursor:?}");
    };
    server(
        &mut m,
        ServerMessage::Cursor {
            uri,
            position,
            source: CursorSource::Editor,
        },
    );
    server(&mut m, snap.clone());
    assert_eq!(m.snapshot, shown, "manual mode keeps the view");
    assert!(m.held.snapshot.is_some());
    assert!(m.held.cursor.is_some());
    // F: follow again, the held state is shown.
    press(&mut m, &["F"]);
    assert!(m.follow);
    let ServerMessage::Snapshot(expected) = snap else {
        panic!("stream layout");
    };
    assert_eq!(m.snapshot.as_ref(), Some(&*expected));
    assert!(m.held.snapshot.is_none());
}

#[test]
fn manual_mode_still_follows_its_own_moves() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    press(&mut m, &["F"]);
    let msgs = load_stream("fail_mid");
    // The TUI's own key moves arrive with the keyboard source: shown at once.
    server(&mut m, msgs[4].clone());
    server(&mut m, msgs[5].clone());
    assert!(m.held.snapshot.is_none());
    let ServerMessage::Snapshot(expected) = msgs[5].clone() else {
        panic!("stream layout");
    };
    assert_eq!(m.snapshot.as_ref(), Some(&*expected));
}

#[test]
fn goto_navigates_the_editor_when_attached_and_moves_the_cursor_when_standalone() {
    if crate::data_gate::absent() {
        return;
    }
    // Attached: Navigate to the selected step.
    let mut m = attach_model();
    server(&mut m, connected(Mode::Lsp));
    feed(&mut m, &up_to_snapshot("fail_mid", 1)[1..]);
    let e = press(&mut m, &["g"]);
    assert!(
        e.iter()
            .any(|e| matches!(e, Effect::Send(ClientMessage::Navigate { .. }))),
        "{e:?}"
    );
    assert!(!e.iter().any(|e| matches!(e, Effect::MoveCursor { .. })));
    // Standalone: a local cursor move with the keyboard source.
    let mut m = model_at("fail_mid", 1);
    let e = press(&mut m, &["Enter"]);
    assert!(
        e.iter().any(|e| matches!(
            e,
            Effect::MoveCursor {
                source: CursorSource::Keyboard,
                ..
            }
        )),
        "{e:?}"
    );
    assert!(!e
        .iter()
        .any(|e| matches!(e, Effect::Send(ClientMessage::Navigate { .. }))));
}

#[test]
fn step_and_line_keys_move_the_cursor() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    let at = m.cursor.as_ref().map(|c| c.position).expect("a cursor");
    let pos = |e: &[Effect]| {
        e.iter().find_map(|e| match e {
            Effect::MoveCursor { position, .. } => Some(*position),
            _ => None,
        })
    };
    let next = pos(&press(&mut m, &["n"])).expect("n moves");
    assert!((next.line, next.character) > (at.line, at.character));
    let prev = pos(&press(&mut m, &["p"])).expect("p moves");
    assert!((prev.line, prev.character) < (at.line, at.character));
    let down = pos(&press(&mut m, &["+"])).expect("+ moves");
    assert_eq!(down.line, at.line + 1);
    let up = pos(&press(&mut m, &["-"])).expect("- moves");
    assert_eq!(up.line, at.line - 1);
    let decl = pos(&press(&mut m, &["N"])).expect("N moves");
    assert!(decl.line > at.line);
}

#[test]
fn copy_gives_the_selected_text() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    let e = press(&mut m, &["y"]);
    let copied = e.iter().find_map(|e| match e {
        Effect::Copy(t) => Some(t.clone()),
        _ => None,
    });
    let copied = copied.expect("y copies");
    assert!(!copied.is_empty());
}

#[test]
fn outline_jumps_to_a_declaration() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("structures", 2);
    press(&mut m, &["f"]);
    assert!(matches!(m.overlay, Some(Overlay::Outline { .. })));
    let e = press(&mut m, &["j", "Enter"]);
    assert_eq!(m.overlay, None);
    assert!(
        e.iter().any(|e| matches!(e, Effect::MoveCursor { .. })),
        "{e:?}"
    );
}

#[test]
fn navigation_keys_do_not_rebuild_the_layout() {
    if crate::data_gate::absent() {
        return;
    }
    layout_is_reused();
}

#[test]
fn navigation_keys_do_not_rebuild_the_layout_catches_the_planted_fault() {
    let r = std::panic::catch_unwind(|| {
        oxilean_tui::faults::with_fault(
            oxilean_tui::faults::TuiFault::RebuildEveryUpdate,
            layout_is_reused,
        )
    });
    assert!(
        r.is_err(),
        "a layout rebuilt on every message must be caught"
    );
}

fn layout_is_reused() {
    let mut m = model_at("combinators", 2);
    render(&mut m);
    let builds = m.scene_builds;
    assert!(builds >= 1);
    let before = m.tableau.selection;
    press(&mut m, &["j", "j", "l", "h", "k", "S-Right", "S-Down", "c"]);
    for _ in 0..5 {
        render(&mut m);
    }
    assert_eq!(
        m.scene_builds, builds,
        "selection moves and redraws reuse the layout"
    );
    assert_ne!(m.tableau.selection, before, "the keys moved the selection");
    // A layout setting rebuilds it, once.
    press(&mut m, &["t"]);
    render(&mut m);
    render(&mut m);
    assert_eq!(m.scene_builds, builds + 1);
    // So does a resize that changes the width cap of the boxes (a resize that does not
    // change any layout input keeps the layout).
    update(&mut m, Msg::Resize(139, 44));
    render(&mut m);
    assert_eq!(m.scene_builds, builds + 1);
    update(&mut m, Msg::Resize(50, 30));
    render(&mut m);
    assert_eq!(m.scene_builds, builds + 2);
}

#[test]
fn a_new_snapshot_of_the_same_proof_keeps_the_selection() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    press(&mut m, &["k"]);
    let sel = m.tableau.selection;
    // The same snapshot again (as after a re-elaboration that changed nothing).
    let again = snapshots("fail_mid").remove(0);
    server(&mut m, again);
    assert_eq!(m.tableau.selection, sel);
}

#[test]
fn compact_selection_and_column_toggles() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    press(&mut m, &["1", "j", "j"]);
    assert_eq!(m.compact.selected, 2);
    press(&mut m, &["k"]);
    assert_eq!(m.compact.selected, 1);
    press(&mut m, &["b", "a"]);
    assert!(!m.compact.show_before && !m.compact.show_after);
}

#[test]
fn keys_unknown_to_the_mode_do_nothing() {
    if crate::data_gate::absent() {
        return;
    }
    let mut m = model_at("fail_mid", 1);
    press(&mut m, &["4"]);
    let before = format!("{:?}", m.tableau);
    let e = update(&mut m, Msg::Key(key("t")));
    assert!(e.is_empty());
    assert_eq!(
        format!("{:?}", m.tableau),
        before,
        "t has no meaning in mode 4"
    );
}

#[test]
fn the_cursor_position_is_kept_from_cursor_messages() {
    let mut m = model();
    server(
        &mut m,
        ServerMessage::Cursor {
            uri: "file:///x.lean".to_string(),
            position: Position::lsp(4, 2),
            source: CursorSource::CursorFile,
        },
    );
    let c = m.cursor.as_ref().expect("cursor");
    assert_eq!(c.position, Position::lsp(4, 2));
    assert_eq!(c.source, CursorSource::CursorFile);
}

#[test]
fn mouse_clicks_select_rows_and_the_wheel_scrolls() {
    if crate::data_gate::absent() {
        return;
    }
    use oxilean_tui::model::ClickAction;
    use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let mut m = model_at("combinators", 2);
    render(&mut m);
    let before = m.tableau.selection;
    // A visible row other than the selected one.
    let target = m
        .click_targets
        .iter()
        .find(|t| matches!(&t.action, ClickAction::SelectRow(r) if Some(*r) != before))
        .cloned()
        .expect("a clickable row");
    let ClickAction::SelectRow(row) = target.action.clone() else {
        panic!("{target:?}");
    };
    let mouse = |kind, column, row| MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    update(
        &mut m,
        Msg::Mouse(mouse(
            MouseEventKind::Down(MouseButton::Left),
            target.area.x,
            target.area.y,
        )),
    );
    assert_eq!(m.tableau.selection, Some(row), "the click selects the row");
    let camera = m.tableau.camera;
    update(
        &mut m,
        Msg::Mouse(mouse(MouseEventKind::ScrollDown, 10, 10)),
    );
    assert_ne!(m.tableau.camera, camera, "the wheel scrolls");
    // In the declaration selector, a click on an entry picks it.
    press(&mut m, &["f"]);
    render(&mut m);
    let pick = m
        .click_targets
        .iter()
        .find(|t| matches!(t.action, ClickAction::PickOutline(_)))
        .cloned()
        .expect("an outline entry");
    let e = update(
        &mut m,
        Msg::Mouse(mouse(
            MouseEventKind::Down(MouseButton::Left),
            pick.area.x,
            pick.area.y,
        )),
    );
    assert!(
        e.iter().any(|e| matches!(e, Effect::MoveCursor { .. })),
        "{e:?}"
    );
}

/// GK-m04: a click on a completed box's title, or on its completion row, selects the box.
#[test]
fn clicks_select_a_completed_box() {
    if crate::data_gate::absent() {
        return;
    }
    use oxilean_tui::model::ClickAction;
    use oxilean_tui::scene::content::{BoxState, RowKind};
    use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    // On `exact hp`: its box (the current step) is in view.
    let mut m = model_at("intro", 2);
    render(&mut m);
    let scene = m.scene.clone().expect("a tableau scene");
    // Boxes whose only content is the completion row `✓ goal closed`.
    let done: Vec<usize> = scene
        .boxes
        .iter()
        .filter(|b| b.content.state == BoxState::Complete || b.current)
        .filter(|b| {
            b.content
                .rows
                .iter()
                .any(|r| r.lines.iter().flatten().any(|s| s.text.contains('✓')))
        })
        .map(|b| b.content.node)
        .collect();
    assert!(!done.is_empty(), "the stream has a completed box");
    let mouse = |column, row| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    let mut clicked = 0;
    for t in m.click_targets.clone() {
        let ClickAction::SelectRow(r) = t.action else {
            continue;
        };
        if r.row != RowKind::Box || !done.contains(&r.node) {
            continue;
        }
        // The title row (the first row of the target) and the completion row (the last).
        for y in [t.area.y, t.area.y + t.area.height - 1] {
            m.tableau.selection = None;
            update(&mut m, Msg::Mouse(mouse(t.area.x + 1, y)));
            assert_eq!(m.tableau.selection.map(|s| s.node), Some(r.node));
            clicked += 1;
        }
    }
    assert!(
        clicked >= 2,
        "no completed box was clickable: done {done:?}, box regions {:?}, targets {:?}",
        scene
            .regions
            .iter()
            .filter(|r| r.row == RowKind::Box)
            .map(|r| (r.node, r.rect))
            .collect::<Vec<_>>(),
        m.click_targets.len()
    );
}

/// GK-T02: a snapshot or diagnostics message of another file than the cursor's is not shown
/// (a server that sends another file's state at the focused cursor cannot make the TUI show
/// it); in manual mode a held snapshot of another file is not kept either.
fn other_file_violations() -> Vec<String> {
    let mut out = Vec::new();
    let mut m = attach_model();
    server(&mut m, connected(Mode::Lsp));
    let stream = load_stream("fail_mid");
    let first_snapshot = stream
        .iter()
        .position(|x| matches!(x, ServerMessage::Snapshot(_)))
        .unwrap_or(stream.len());
    feed(&mut m, &stream[1..=first_snapshot.min(stream.len() - 1)]);
    let (Some(shown), Some(seq)) = (m.snapshot.clone(), Some(m.snapshot_seq)) else {
        out.push("no snapshot to start from".to_string());
        return out;
    };
    let other = "file:///fixtures/other.lean";
    let mut foreign = shown.clone();
    foreign.uri = Some(other.to_string());
    foreign.generation += 7;
    server(&mut m, ServerMessage::Snapshot(Box::new(foreign.clone())));
    if m.snapshot.as_ref().and_then(|s| s.uri.as_deref()) == Some(other) || m.snapshot_seq != seq {
        out.push("another file's snapshot was shown at the cursor".to_string());
    }
    server(
        &mut m,
        ServerMessage::Diagnostics {
            uri: other.to_string(),
            generation: 9,
            items: Vec::new(),
        },
    );
    if m.diagnostics.as_ref().map(|d| d.0.as_str()) == Some(other) {
        out.push("another file's diagnostics were shown".to_string());
    }
    // Manual mode: an editor move of this file is held; another file's snapshot is not.
    press(&mut m, &["f"]);
    server(
        &mut m,
        ServerMessage::Cursor {
            uri: "file:///fixtures/s10_fail_mid.lean".to_string(),
            position: Position::lsp(5, 2),
            source: CursorSource::Editor,
        },
    );
    server(&mut m, ServerMessage::Snapshot(Box::new(foreign)));
    if m.held.snapshot.as_ref().and_then(|s| s.uri.as_deref()) == Some(other) {
        out.push("another file's snapshot was held for the cursor".to_string());
    }
    // The cursor moves to the other file: its snapshot is shown from then on.
    press(&mut m, &["f"]);
    server(
        &mut m,
        ServerMessage::Cursor {
            uri: other.to_string(),
            position: Position::lsp(0, 0),
            source: CursorSource::Editor,
        },
    );
    let mut theirs = shown;
    theirs.uri = Some(other.to_string());
    server(&mut m, ServerMessage::Snapshot(Box::new(theirs)));
    if m.snapshot.as_ref().and_then(|s| s.uri.as_deref()) != Some(other) {
        out.push("the snapshot of the file the cursor moved to was not shown".to_string());
    }
    out
}

#[test]
fn another_files_snapshot_and_diagnostics_are_not_shown() {
    if crate::data_gate::absent() {
        return;
    }
    let out = other_file_violations();
    assert!(out.is_empty(), "{}", out.join("\n"));
}

#[test]
fn another_files_snapshot_catches_the_planted_fault() {
    let out = oxilean_tui::faults::with_fault(
        oxilean_tui::faults::TuiFault::ShowOtherFile,
        other_file_violations,
    );
    assert!(
        !out.is_empty(),
        "the planted fault ShowOtherFile was not caught"
    );
}
