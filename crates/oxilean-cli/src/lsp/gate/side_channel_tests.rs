//! What reaches a side-channel client, and the editor through the side channel:
//!
//! - GK-T02: two open files; a change of the file not in focus sends no diagnostics and no
//!   snapshot of it to a client. Planted fault `l_other_file` (another file's elaboration is
//!   broadcast as the focused file's).
//! - GK-M10 (part e of the verifier's `scen_d.py`): a `navigate` to a URI that is not a `file:`
//!   URI of an open document or of a file inside a workspace folder gets an `error` for the
//!   client and no `window/showDocument` reaches the editor; a file of the workspace (also by a
//!   `..` path that stays inside) is shown under its normalised URI. Planted fault: none needed
//!   beyond the check itself (`drop_navigate` in `tests.rs` keeps the positive case honest).
//! - GK-M09 (the verifier's `scen_e.py`): a discovery directory whose socket path is too long
//!   makes the server fall back to TCP; the fallback is announced to the user
//!   (`window/showMessage`), a client with the record's secret is served, a client without it
//!   gets one `error` and the end of the connection, and its `navigate` never reaches the
//!   editor. Planted fault: `TransportFault::NoSecretCheck`.

use super::harness::{temp_dir, wait_for_discovery, Editor, WAIT};
use crate::lsp::infoview::SideChannelOptions;
use crate::lsp::server::{ServerFaults, ServerOptions};
use oxilean_infoview::protocol::{ClientMessage, Position as InfoPosition, ServerMessage};
use oxilean_infoview::transport::{
    list_records, ClientEvent, Endpoint, InfoviewClient, StreamClient, TransportFault,
};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_millis(1500);
const TEXT: &str = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";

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

fn doc_pos(uri: &str, line: u32, character: u32) -> Value {
    json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}})
}

/// Every message of `client` until it is quiet for `quiet`.
fn drain(client: &StreamClient, quiet: Duration) -> Vec<ServerMessage> {
    let mut out = Vec::new();
    while let Ok(ev) = client.recv_timeout(quiet) {
        match ev {
            ClientEvent::Message(m) => out.push(m),
            ClientEvent::Disconnected => break,
            ClientEvent::Malformed(_) | ClientEvent::Unknown(_) => {}
        }
    }
    out
}

fn uri_of(m: &ServerMessage) -> Option<&str> {
    match m {
        ServerMessage::Diagnostics { uri, .. } | ServerMessage::Cursor { uri, .. } => Some(uri),
        ServerMessage::Snapshot(s) => s.uri.as_deref(),
        _ => None,
    }
}

// ── GK-T02: another file's elaboration ──────────────────────────────────────────────────────

/// A and B are open, the cursor is in A; B is changed and re-elaborated. No diagnostics,
/// cursor or snapshot of B reaches the client, and no message names A with B's content.
fn check_other_file(options: ServerOptions, dir: &Path) -> Result<(), String> {
    let a = "file:///gate/Focus.lean";
    let b = "file:///gate/Other.lean";
    let mut editor = Editor::start(options);
    if !wait_for_discovery(dir) {
        return Err("no discovery record".to_string());
    }
    let mut client = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    let _ = client.send(&ClientMessage::Ready {
        protocol_version: None,
        client: None,
        secret: None,
    });
    editor.open(a, TEXT);
    editor.open(b, TEXT);
    editor.next_diagnostics(a).ok_or("no diagnostics of A")?;
    editor.next_diagnostics(b).ok_or("no diagnostics of B")?;
    editor.notify("oxilean/cursorMoved", doc_pos(a, 1, 2));
    let before = drain(&client, QUIET);
    if !before
        .iter()
        .any(|m| matches!(m, ServerMessage::Snapshot(s) if s.uri.as_deref() == Some(a)))
    {
        return Err(format!("no snapshot of A at the cursor: {before:?}"));
    }
    // B gets a failing proof; its diagnostics change.
    editor.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": b, "version": 2},
               "contentChanges": [{"text": "theorem t (p q : Prop) (hp : p) : q := by\n  exact hp\n"}]}),
    );
    let published = editor
        .wait_for(WAIT, |m| {
            m["method"] == "textDocument/publishDiagnostics"
                && m["params"]["uri"] == b
                && m["params"]["version"] == json!(2)
        })
        .ok_or("B was not re-elaborated")?;
    if published["params"]["diagnostics"]
        .as_array()
        .is_none_or(|d| d.is_empty())
    {
        return Err(format!("B's change produced no diagnostic: {published}"));
    }
    let after = drain(&client, QUIET);
    let leaked: Vec<String> = after
        .iter()
        .map(|m| format!("{} {:?}", m.type_name(), uri_of(m)))
        .collect();
    if !after.is_empty() {
        return Err(format!(
            "a change of the file not in focus reached the client: {leaked:?}"
        ));
    }
    drop(client);
    editor.finish()
}

#[test]
fn another_files_change_does_not_reach_the_client() {
    let dir = temp_dir("otherfile");
    let result = check_other_file(side_options(&dir, None), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_l_other_file_is_caught() {
    let dir = temp_dir("lother");
    let mut options = side_options(&dir, None);
    options.faults.l_other_file = true;
    let result = check_other_file(options, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        result.is_err(),
        "the other-file check passed with l_other_file"
    );
}

// ── GK-M10: navigate URIs ───────────────────────────────────────────────────────────────────

/// A workspace below the temp dir with `in.lean`, `sub/`, and `link.lean`, a symbolic link to a
/// file outside it (on Unix). Returns the workspace and the outside file.
fn workspace(label: &str) -> (PathBuf, PathBuf) {
    let base = temp_dir(label);
    let ws = base.join("ws");
    let outside = base.join("outside.lean");
    std::fs::create_dir_all(ws.join("sub")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(ws.join("in.lean"), TEXT).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&outside, TEXT).unwrap_or_else(|e| panic!("{e}"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, ws.join("link.lean")).unwrap_or_else(|e| panic!("{e}"));
    (ws, outside)
}

fn file_uri(path: &Path) -> String {
    crate::lsp::server::path_to_file_uri(&path.to_string_lossy())
}

/// The refused URIs each get an `error`, none reaches the editor; the accepted ones become
/// `window/showDocument` with the normalised URI.
fn check_navigate_uris(dir: &Path, ws: &Path, outside: &Path) -> Result<(), String> {
    let folders = json!([{"uri": file_uri(ws), "name": "ws"}]);
    let mut editor = Editor::start_with_capabilities_and_root(
        side_options(dir, None),
        Editor::default_capabilities(),
        folders,
    );
    if !wait_for_discovery(dir) {
        return Err("no discovery record".to_string());
    }
    let mut client = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    let _ = drain(&client, Duration::from_millis(300));
    let ws_uri = file_uri(ws);
    let mut refused = vec![
        "file:///etc/passwd".to_string(),
        "https://example.com/x".to_string(),
        "command:workbench.action.terminal.new".to_string(),
        format!("{ws_uri}/../../../../../../etc/hosts"),
        "vscode://settings".to_string(),
        "file:///nonexistent/dir/x.lean".to_string(),
        file_uri(outside),
        format!("{ws_uri}/../outside.lean"),
    ];
    if cfg!(unix) {
        refused.push(format!("{ws_uri}/link.lean"));
    }
    let mut bad = Vec::new();
    for uri in &refused {
        let _ = client.send(&ClientMessage::Navigate {
            uri: uri.clone(),
            position: InfoPosition::lsp(0, 0),
        });
        let got = drain(&client, Duration::from_millis(500));
        if !got.iter().any(|m| matches!(m, ServerMessage::Error { .. })) {
            bad.push(format!("{uri}: no error for the client ({got:?})"));
        }
    }
    if let Some(req) = editor.wait_for(QUIET, |m| m["method"] == "window/showDocument") {
        bad.push(format!("a refused navigate reached the editor: {req}"));
    }
    let real_in = std::fs::canonicalize(ws.join("in.lean")).map_err(|e| e.to_string())?;
    for uri in [
        format!("{ws_uri}/in.lean"),
        format!("{ws_uri}/sub/../in.lean"),
    ] {
        let _ = client.send(&ClientMessage::Navigate {
            uri: uri.clone(),
            position: InfoPosition::lsp(1, 2),
        });
        match editor.wait_for(WAIT, |m| m["method"] == "window/showDocument") {
            Some(req) if req["params"]["uri"] == file_uri(&real_in) => {}
            other => bad.push(format!("{uri}: {other:?}")),
        }
    }
    drop(client);
    editor.finish()?;
    if bad.is_empty() {
        Ok(())
    } else {
        Err(bad.join("\n"))
    }
}

#[test]
fn navigate_shows_only_open_documents_and_workspace_files() {
    let dir = temp_dir("navuris");
    let (ws, outside) = workspace("navws");
    let result = check_navigate_uris(&dir, &ws, &outside);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(ws.parent().unwrap_or(&ws));
    if let Err(e) = result {
        panic!("{e}");
    }
}

// ── GK-M09: the TCP fallback and its secret ─────────────────────────────────────────────────

/// A discovery directory whose socket path exceeds the platform's limit.
fn long_dir(label: &str) -> PathBuf {
    let dir = temp_dir(label).join("long".repeat(30));
    oxilean_infoview::transport::discovery::ensure_private_dir(&dir)
        .unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// Reads raw lines until the server closes the connection or `limit` passes.
fn raw_lines(reader: &mut BufReader<std::net::TcpStream>, limit: Duration) -> (Vec<Value>, bool) {
    let start = Instant::now();
    let mut out = Vec::new();
    let mut line = String::new();
    while start.elapsed() < limit {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return (out, true),
            Ok(_) => {
                if let Ok(v) = serde_json::from_str(line.trim_end()) {
                    out.push(v);
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => return (out, true),
        }
    }
    (out, false)
}

fn check_tcp_fallback(options: ServerOptions, dir: &Path) -> Result<(), String> {
    let uri = "file:///gate/Tcp.lean";
    let mut editor = Editor::start(options);
    if !wait_for_discovery(dir) {
        return Err("no discovery record".to_string());
    }
    let mut bad = Vec::new();
    let record = list_records(dir)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find_map(|l| l.record.ok())
        .ok_or("no readable record")?;
    let port = match record.endpoint {
        Endpoint::Tcp { port, .. } => port,
        ref other => return Err(format!("no TCP fallback: {other:?}")),
    };
    if record.secret.is_none() {
        bad.push("the TCP record has no secret".to_string());
    }
    match editor.wait_for(WAIT, |m| m["method"] == "window/showMessage") {
        Some(m)
            if m["params"]["message"]
                .as_str()
                .is_some_and(|t| t.contains("TCP") && t.contains("secret")) => {}
        other => bad.push(format!("the fallback was not announced: {other:?}")),
    }
    editor.open(uri, TEXT);
    editor.next_diagnostics(uri).ok_or("no diagnostics")?;
    // Without the secret: `connected` naming nothing, then one error and the end.
    let raw = std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let _ = raw.set_read_timeout(Some(Duration::from_millis(100)));
    let mut writer = raw.try_clone().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(raw);
    let (first, _) = raw_lines(&mut reader, Duration::from_millis(500));
    if first.len() != 1 || first[0]["type"] != "connected" || !first[0]["file_uri"].is_null() {
        bad.push(format!("before the secret: {first:?}"));
    }
    let _ = writer.write_all(
        b"{\"type\":\"navigate\",\"uri\":\"file:///gate/Tcp.lean\",\"position\":{\"line\":0,\"character\":0}}\n",
    );
    editor.notify("oxilean/cursorMoved", doc_pos(uri, 1, 2));
    let (lines, ended) = raw_lines(&mut reader, Duration::from_secs(3));
    let types: Vec<&str> = lines.iter().filter_map(|v| v["type"].as_str()).collect();
    if types != ["error"] || !ended {
        bad.push(format!(
            "without the secret: {types:?} (ended {ended}), want one error and the end"
        ));
    }
    if let Some(req) = editor.wait_for(QUIET, |m| m["method"] == "window/showDocument") {
        bad.push(format!(
            "navigate without the secret reached the editor: {req}"
        ));
    }
    // With the secret (from the record): served.
    let mut client = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    let _ = client.send(&ClientMessage::Ready {
        protocol_version: None,
        client: None,
        secret: None,
    });
    let got = drain(&client, QUIET);
    if !got
        .iter()
        .any(|m| matches!(m, ServerMessage::Snapshot(s) if s.uri.as_deref() == Some(uri)))
    {
        bad.push(format!("a client with the secret was not served: {got:?}"));
    }
    // Its second `connected` names the session the first one hid.
    if !got.iter().any(|m| {
        matches!(m, ServerMessage::Connected { file_uri: Some(f), editor: Some(_), .. } if f == uri)
    }) {
        bad.push(format!("no full `connected` after the secret: {got:?}"));
    }
    // Its `navigate` reaches the editor (the file is open).
    let _ = client.send(&ClientMessage::Navigate {
        uri: uri.to_string(),
        position: InfoPosition::lsp(0, 0),
    });
    if editor
        .wait_for(WAIT, |m| m["method"] == "window/showDocument")
        .is_none()
    {
        bad.push("navigate with the secret did not reach the editor".to_string());
    }
    drop(client);
    editor.finish()?;
    if bad.is_empty() {
        Ok(())
    } else {
        Err(bad.join("\n"))
    }
}

#[test]
fn tcp_fallback_is_announced_and_needs_the_secret() {
    let dir = long_dir("tcpfb");
    let result = check_tcp_fallback(side_options(&dir, None), &dir);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap_or(&dir));
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_no_secret_check_is_caught_by_the_lsp() {
    let dir = long_dir("tcpns");
    let result = check_tcp_fallback(
        side_options(&dir, Some(TransportFault::NoSecretCheck)),
        &dir,
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap_or(&dir));
    assert!(
        result.is_err(),
        "the TCP check passed without the secret check"
    );
}
