//! G-j and G-k. Each check is a function returning `Err(why)` when the server misbehaves; the
//! gate test asserts it passes on the shipped server, and the fault test asserts it fails with
//! the planted fault switched on (so the check is known to catch it).

use super::harness::{fixture, fixture_uri, temp_dir, wait_for_discovery, Editor, WAIT};
use super::oracle::{find, lsp_position, oracle};
use crate::lsp::infoview::SideChannelOptions;
use crate::lsp::server::{ServerFaults, ServerOptions};
use oxilean_infoview::protocol::{ClientMessage, Position as InfoPosition, ServerMessage};
use oxilean_infoview::transport::{ClientEvent, InfoviewClient, StreamClient, TransportFault};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

fn plain_options() -> ServerOptions {
    ServerOptions::default()
}

fn side_options(dir: &Path, fault: Option<TransportFault>) -> ServerOptions {
    ServerOptions {
        side_channel: SideChannelOptions {
            enabled: true,
            dir: Some(dir.to_path_buf()),
            fault,
            no_file_focused: false,
        },
        faults: ServerFaults::default(),
        verbose: false,
    }
}

fn pos(line: u32, character: u32) -> Value {
    json!({"line": line, "character": character})
}

fn doc_pos(uri: &str, line: u32, character: u32) -> Value {
    json!({"textDocument": {"uri": uri}, "position": pos(line, character)})
}

/// The `(line, character)` of the start of the diagnostics' ranges.
fn starts(diags: &Value) -> Vec<(u64, u64)> {
    diags["diagnostics"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| {
                    (
                        d["range"]["start"]["line"].as_u64().unwrap_or(u64::MAX),
                        d["range"]["start"]["character"]
                            .as_u64()
                            .unwrap_or(u64::MAX),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

// ── didOpen / didChange ─────────────────────────────────────────────────────────────────────

/// didOpen publishes the frontend's diagnostics (the failing `exact hp` of `s10_fail_mid`);
/// an incremental didChange that inserts a line above moves every one of them a line down,
/// tagged with the new version.
fn check_did_change_moves_diagnostics(
    options: ServerOptions,
    wait: Duration,
) -> Result<(), String> {
    let name = "s10_fail_mid";
    let src = fixture(name);
    let uri = fixture_uri(name);
    let mut editor = Editor::start(options);
    editor.open(&uri, &src);
    let first = editor
        .next_diagnostics(&uri)
        .ok_or("no diagnostics after didOpen")?;
    let failing = lsp_position(&src, find(&src, "exact hp", 1));
    let before = starts(&first);
    if !before.contains(&(failing.0 as u64, failing.1 as u64)) {
        return Err(format!(
            "didOpen: no diagnostic at the failing step {failing:?}: {first}"
        ));
    }
    editor.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 2},
               "contentChanges": [{"range": {"start": pos(0, 0), "end": pos(0, 0)}, "text": "\n"}]}),
    );
    let moved = editor
        .wait_for(wait, |m| {
            m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri.as_str()
        })
        .map(|m| m["params"].clone())
        .ok_or("no diagnostics after didChange (the change was not elaborated)")?;
    if moved["version"] != json!(2) {
        return Err(format!("didChange diagnostics without version 2: {moved}"));
    }
    let expected: Vec<(u64, u64)> = before.iter().map(|&(l, c)| (l + 1, c)).collect();
    if starts(&moved) != expected {
        return Err(format!(
            "didChange: expected {expected:?}, got {:?}",
            starts(&moved)
        ));
    }
    editor.finish()
}

#[test]
fn did_open_then_did_change_moves_the_diagnostics() {
    if crate::test_data::absent() {
        return;
    }
    if let Err(e) = check_did_change_moves_diagnostics(plain_options(), WAIT) {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_no_reelaboration_on_did_change_is_caught() {
    if crate::test_data::absent() {
        return;
    }
    let mut options = plain_options();
    options.faults.no_reelaborate_on_change = true;
    let result = check_did_change_moves_diagnostics(options, Duration::from_secs(5));
    assert!(
        result.is_err(),
        "the didChange check passed with the dispatcher not re-elaborating"
    );
}

// ── UTF-16 ranges ───────────────────────────────────────────────────────────────────────────

/// `s09_unicode` with the last tactic of `astral` broken (`exact h𝔸` for `h𝔹`): the
/// diagnostic's range is in UTF-16 code units on a line with characters outside the BMP (each
/// counts 2), and plainGoal at a UTF-16 column there finds the step.
fn check_utf16(options: ServerOptions) -> Result<(), String> {
    let name = "s09_unicode";
    let good = fixture(name);
    let src = good.replacen("exact h𝔸; exact h𝔹", "exact h𝔸; exact h𝔸", 1);
    if src == good {
        return Err("the fixture changed; the planted error is gone".to_string());
    }
    let uri = fixture_uri(name);
    let mut editor = Editor::start(options);
    editor.open(&uri, &src);
    let diags = editor.next_diagnostics(&uri).ok_or("no diagnostics")?;
    let at = find(&src, "exact h𝔸", 1);
    let (line, start) = lsp_position(&src, at);
    let end = start + "exact h𝔸".encode_utf16().count() as u32;
    let hit = diags["diagnostics"].as_array().and_then(|a| {
        a.iter().find(|d| {
            d["range"]["start"] == pos(line, start) && d["range"]["end"] == pos(line, end)
        })
    });
    if hit.is_none() {
        return Err(format!(
            "no diagnostic at {line}:{start}-{end} (UTF-16): {diags}"
        ));
    }
    // A step after a character outside the BMP (`/- 🦀 -/ constructor`, a later declaration;
    // the planted change keeps every byte offset): plainGoal at its UTF-16 column equals real
    // Lean's goals there.
    let at = find(&src, "constructor <;>", 0);
    let expected = oracle(name)
        .goals_at(at)
        .ok_or("the oracle has no step at `constructor <;>`")?;
    let (gl, gc) = lsp_position(&src, at);
    let code_points = src[..at]
        .rsplit('\n')
        .next()
        .map_or(0, |l| l.chars().count()) as u32;
    if gc == code_points {
        return Err("the chosen column does not exercise UTF-16".to_string());
    }
    let id = editor.request("oxilean/plainGoal", doc_pos(&uri, gl, gc));
    let goal = editor.response(id).ok_or("plainGoal not answered")?;
    if goal["goals"] != json!(expected) {
        return Err(format!(
            "plainGoal at {gl}:{gc}: {goal}, expected {expected:?}"
        ));
    }
    editor.finish()
}

#[test]
fn utf16_ranges_on_non_ascii_lines() {
    if crate::test_data::absent() {
        return;
    }
    if let Err(e) = check_utf16(plain_options()) {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_code_point_columns_is_caught() {
    if crate::test_data::absent() {
        return;
    }
    let mut options = plain_options();
    options.faults.code_point_columns = true;
    assert!(
        check_utf16(options).is_err(),
        "the UTF-16 check passed with columns read as code points"
    );
}

// ── plainGoal against the oracle: `plain_goal_tests` (every position of every fixture) ──────

/// An untraced declaration: plainGoal is `null` and tacticState says why.
#[test]
fn untraced_declaration_has_no_plain_goal_but_a_reason() {
    let src = "def double (n : Nat) : Nat := n + n\n";
    let uri = "file:///gate/Untraced.lean";
    let mut editor = Editor::start(plain_options());
    editor.open(uri, src);
    let id = editor.request("oxilean/plainGoal", doc_pos(uri, 0, 31));
    assert_eq!(editor.response(id), Some(Value::Null));
    let id = editor.request("oxilean/tacticState", doc_pos(uri, 0, 31));
    let state = editor.response(id).unwrap_or(Value::Null);
    assert_eq!(state["proof"], "untraced", "{state}");
    assert!(state["reason"]["reason"].is_string(), "{state}");
    if let Err(e) = editor.finish() {
        panic!("{e}");
    }
}

/// tacticState at the failing step: before, after, the diff and the error, from the trace.
#[test]
fn tactic_state_has_before_after_and_diff() {
    if crate::test_data::absent() {
        return;
    }
    let name = "s10_fail_mid";
    let src = fixture(name);
    let uri = fixture_uri(name);
    let mut editor = Editor::start(plain_options());
    editor.open(&uri, &src);
    let (line, character) = lsp_position(&src, find(&src, "exact hp", 1));
    let id = editor.request("oxilean/tacticState", doc_pos(&uri, line, character));
    let state = editor.response(id).unwrap_or(Value::Null);
    assert_eq!(state["proof"], "traced", "{state}");
    let steps = state["steps"].as_array().cloned().unwrap_or_default();
    assert!(!steps.is_empty(), "{state}");
    let step = steps
        .iter()
        .find(|s| {
            s["error"].is_object()
                && s["range"]["start"]["line"] == json!(line)
                && s["range"]["start"]["character"] == json!(character)
        })
        .unwrap_or_else(|| panic!("no failing `exact hp` step: {state}"));
    assert!(step["goals_before"].is_array(), "{step}");
    assert!(step["goals_after"].is_array(), "{step}");
    assert!(step.get("diff").is_some(), "{step}");
    if let Err(e) = editor.finish() {
        panic!("{e}");
    }
}

// ── side channel ────────────────────────────────────────────────────────────────────────────

/// Waits for the next message of `client` that `pred` accepts, collecting all messages.
fn next_message(
    client: &StreamClient,
    seen: &mut Vec<ServerMessage>,
    wait: Duration,
    pred: impl Fn(&ServerMessage) -> bool,
) -> Option<ServerMessage> {
    let deadline = Instant::now() + wait;
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        match client.recv_timeout(left) {
            Ok(ClientEvent::Message(m)) => {
                seen.push(m.clone());
                if pred(&m) {
                    return Some(m);
                }
            }
            Ok(ClientEvent::Malformed(_) | ClientEvent::Unknown(_)) => {}
            Ok(ClientEvent::Disconnected) | Err(_) => return None,
        }
    }
}

/// A side-channel client connects while the LSP runs: its first message is `connected`; an
/// `oxilean/cursorMoved` then produces `file_focused`, `cursor` and a `snapshot` for that
/// position with the step's goals.
fn check_cursor_moved_snapshot(options: ServerOptions, dir: &Path) -> Result<(), String> {
    let name = "s10_fail_mid";
    let src = fixture(name);
    let uri = fixture_uri(name);
    let mut editor = Editor::start(options);
    if !wait_for_discovery(dir) {
        return Err("no discovery record".to_string());
    }
    let mut client = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    client
        .send(&ClientMessage::Ready {
            protocol_version: None,
            client: Some("gate".to_string()),
            secret: None,
        })
        .map_err(|e| e.to_string())?;
    editor.open(&uri, &src);
    let mut seen = Vec::new();
    // Drive cursor events until the client hears something (its registration is asynchronous).
    let (line, character) = lsp_position(&src, find(&src, "exact hp", 1));
    let deadline = Instant::now() + WAIT;
    let mut k = 0;
    while seen.is_empty() && Instant::now() < deadline {
        editor.notify(
            "oxilean/cursorMoved",
            doc_pos(&uri, line, character + k % 2),
        );
        k += 1;
        let _ = next_message(&client, &mut seen, Duration::from_millis(200), |_| true);
    }
    match seen.first() {
        Some(ServerMessage::Connected { .. }) => {}
        other => return Err(format!("the first message is not `connected`: {other:?}")),
    }
    let snapshot = next_message(
        &client,
        &mut seen,
        WAIT,
        |m| matches!(m, ServerMessage::Snapshot(s) if s.uri.as_deref() == Some(uri.as_str())),
    )
    .ok_or_else(|| format!("no snapshot after cursorMoved: {seen:?}"))?;
    let ServerMessage::Snapshot(snap) = snapshot else {
        return Err("not a snapshot".to_string());
    };
    if snap.position.line != line {
        return Err(format!(
            "snapshot for line {}, not {line}",
            snap.position.line
        ));
    }
    let goals: Vec<String> = snap
        .shown_goals()
        .iter()
        .map(|g| g.target.clone())
        .collect();
    if goals.first().map(String::as_str) != Some("q") {
        return Err(format!("snapshot goals {goals:?}"));
    }
    // The side channel elaborates with term information: a cursor on a tactic of a tactic
    // proof names `tactic_proof` (without term information it would be
    // `term_info_not_recorded`).
    let data_flow = snap
        .block
        .as_ref()
        .map(|b| serde_json::to_value(&b.data_flow).unwrap_or_default());
    if data_flow
        .as_ref()
        .map(|v| (v["state"].clone(), v["reason"].clone()))
        != Some(("not_applicable".into(), "tactic_proof".into()))
    {
        return Err(format!("data-flow slot {data_flow:?}"));
    }
    // The focus reaches the client either in `connected` (when the editor focused the file
    // before the client registered) or in a `file_focused`.
    let focused = seen.iter().any(|m| match m {
        ServerMessage::Connected { file_uri, .. } => file_uri.as_deref() == Some(uri.as_str()),
        ServerMessage::FileFocused { uri: u } => *u == uri,
        _ => false,
    });
    if !focused {
        return Err(format!("the focus never reached the client: {seen:?}"));
    }
    drop(client);
    editor.finish()
}

#[test]
fn cursor_moved_produces_a_snapshot_on_a_side_channel_client() {
    if crate::test_data::absent() {
        return;
    }
    let dir = temp_dir("cursor");
    let result = check_cursor_moved_snapshot(side_options(&dir, None), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_snapshot_before_connected_is_caught() {
    if crate::test_data::absent() {
        return;
    }
    let dir = temp_dir("noconn");
    let result = check_cursor_moved_snapshot(
        side_options(&dir, Some(TransportFault::NoConnectedOnAccept)),
        &dir,
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        result.is_err(),
        "the side-channel check passed with no `connected` before the snapshot"
    );
}

/// A connected client hears `file_focused` each time the editor's cursor moves to another file
/// (A, then B, then A again), and not again while it stays in one file.
fn check_file_focused(options: ServerOptions, dir: &Path) -> Result<(), String> {
    let a = "file:///gate/A.lean";
    let b = "file:///gate/B.lean";
    let text = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
    let mut editor = Editor::start(options);
    if !wait_for_discovery(dir) {
        return Err("no discovery record".to_string());
    }
    let client = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    let mut seen = Vec::new();
    next_message(&client, &mut seen, WAIT, |m| {
        matches!(m, ServerMessage::Connected { .. })
    })
    .ok_or("no `connected`")?;
    editor.open(a, text);
    editor.open(b, text);
    for (uri, line, character) in [(a, 1, 2), (a, 1, 3), (b, 1, 2), (a, 1, 4)] {
        editor.notify("oxilean/cursorMoved", doc_pos(uri, line, character));
        next_message(&client, &mut seen, WAIT, |m| {
            matches!(m, ServerMessage::Cursor { uri: u, position, .. }
                if u == uri && position.character == character)
        })
        .ok_or_else(|| format!("no cursor for {uri}:{line}:{character}: {seen:?}"))?;
    }
    let focused: Vec<&str> = seen
        .iter()
        .filter_map(|m| match m {
            ServerMessage::FileFocused { uri } => Some(uri.as_str()),
            _ => None,
        })
        .collect();
    if focused != [a, b, a] {
        return Err(format!(
            "file_focused sequence {focused:?}, expected [A, B, A]"
        ));
    }
    drop(client);
    editor.finish()
}

#[test]
fn file_focused_follows_the_editor_between_files() {
    let dir = temp_dir("focus");
    let result = check_file_focused(side_options(&dir, None), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_no_file_focused_is_caught() {
    let dir = temp_dir("nofocus");
    let mut options = side_options(&dir, None);
    options.side_channel.no_file_focused = true;
    let result = check_file_focused(options, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        result.is_err(),
        "the focus check passed without file_focused"
    );
}

/// `textDocument/didClose` of the file in focus: an attached client hears `file_closed` (not an
/// `error`), and a client that attaches afterwards gets no cursor, snapshot or diagnostics of
/// the closed file in answer to `ready`.
fn check_file_closed(options: ServerOptions, dir: &Path) -> Result<(), String> {
    let a = "file:///gate/Closed.lean";
    let text = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
    let mut editor = Editor::start(options);
    if !wait_for_discovery(dir) {
        return Err("no discovery record".to_string());
    }
    let client = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    let mut seen = Vec::new();
    // Registered once `connected` arrives: from then on it hears every broadcast.
    next_message(&client, &mut seen, WAIT, |m| {
        matches!(m, ServerMessage::Connected { .. })
    })
    .ok_or("no `connected`")?;
    editor.open(a, text);
    editor.notify("oxilean/cursorMoved", doc_pos(a, 1, 2));
    next_message(&client, &mut seen, WAIT, |m| {
        matches!(m, ServerMessage::Snapshot(_))
    })
    .ok_or_else(|| format!("no snapshot before the close: {seen:?}"))?;
    editor.notify("textDocument/didClose", json!({"textDocument": {"uri": a}}));
    next_message(
        &client,
        &mut seen,
        WAIT,
        |m| matches!(m, ServerMessage::FileClosed { uri } if uri == a),
    )
    .ok_or_else(|| format!("no file_closed: {seen:?}"))?;
    if seen
        .iter()
        .any(|m| matches!(m, ServerMessage::Error { .. }))
    {
        return Err(format!("the close was sent as an error: {seen:?}"));
    }
    drop(client);
    let mut late = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    let mut late_seen = Vec::new();
    match next_message(&late, &mut late_seen, WAIT, |_| true) {
        Some(ServerMessage::Connected { file_uri, .. }) if file_uri.is_none() => {}
        other => return Err(format!("late client: first message {other:?}")),
    }
    late.send(&ClientMessage::Ready {
        protocol_version: None,
        client: None,
        secret: None,
    })
    .map_err(|e| e.to_string())?;
    let replayed = next_message(&late, &mut late_seen, Duration::from_millis(500), |_| true);
    if let Some(m) = replayed {
        return Err(format!(
            "ready after the close replayed {}: {late_seen:?}",
            m.type_name()
        ));
    }
    drop(late);
    editor.finish()
}

#[test]
fn closing_the_focused_file_sends_file_closed() {
    let dir = temp_dir("closed");
    let result = check_file_closed(side_options(&dir, None), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_replay_closed_file_is_caught() {
    let dir = temp_dir("replayclosed");
    let result = check_file_closed(
        side_options(&dir, Some(TransportFault::ReplayClosedFile)),
        &dir,
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        result.is_err(),
        "the close check passed with the closed file replayed"
    );
}

/// A `navigate` from a side-channel client to an open document becomes a
/// `window/showDocument` request to the editor, with the position as the selection.
fn check_navigate(options: ServerOptions, dir: &Path, wait: Duration) -> Result<(), String> {
    let mut editor = Editor::start(options);
    if !wait_for_discovery(dir) {
        return Err("no discovery record".to_string());
    }
    let mut client = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    let target = "file:///gate/Target.lean";
    // A `navigate` shows only an open document or a file of the workspace.
    editor.open(target, "theorem t : True := trivial\n");
    client
        .send(&ClientMessage::Navigate {
            uri: target.to_string(),
            position: InfoPosition::lsp(3, 7),
        })
        .map_err(|e| e.to_string())?;
    let request = editor
        .wait_for(wait, |m| m["method"] == "window/showDocument")
        .ok_or_else(|| format!("no showDocument: {:?}", editor.messages()))?;
    let ok = request["id"].is_number()
        && request["params"]["uri"] == target
        && request["params"]["takeFocus"] == true
        && request["params"]["selection"]["start"] == pos(3, 7);
    if !ok {
        return Err(format!("wrong showDocument request: {request}"));
    }
    drop(client);
    editor.finish()
}

#[test]
fn navigate_produces_window_show_document() {
    let dir = temp_dir("navigate");
    let result = check_navigate(side_options(&dir, None), &dir, WAIT);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_dropped_navigate_is_caught() {
    let dir = temp_dir("dropnav");
    let mut options = side_options(&dir, None);
    options.faults.drop_navigate = true;
    let result = check_navigate(options, &dir, Duration::from_secs(3));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        result.is_err(),
        "the navigate check passed with navigate dropped"
    );
}

/// The stdio loop stays responsive while a side-channel client is connected and silent.
#[test]
fn requests_are_answered_with_a_silent_side_channel_client() {
    let dir = temp_dir("silent");
    let mut editor = Editor::start(side_options(&dir, None));
    assert!(wait_for_discovery(&dir), "no discovery record");
    let client = StreamClient::connect_discovered(&dir);
    assert!(client.is_ok(), "{:?}", client.err());
    let uri = "file:///gate/Silent.lean";
    editor.open(uri, "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n");
    let id = editor.request("oxilean/plainGoal", doc_pos(uri, 1, 2));
    let goal = editor.response(id).unwrap_or(Value::Null);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(goal["goals"][0], "p : Prop\nhp : p\n⊢ p", "{goal}");
    drop(client);
    if let Err(e) = editor.finish() {
        panic!("{e}");
    }
}
