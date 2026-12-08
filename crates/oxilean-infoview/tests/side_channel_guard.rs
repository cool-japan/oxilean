//! The side channel's guards (GK-M08, GK-M09): what a client the server cannot trust, or a
//! client that stops reading, can do to it.
//!
//! - `secret-required` (adopted from the verifier's `scen_e.py`): on TCP, a client that does not
//!   present the secret of the discovery record gets a `connected` that names no file, editor
//!   or workspace folder, then one `error` and the end of the connection, and nothing else: no
//!   broadcast, no replay. Its `navigate` and `set_cursor` never reach the application. A
//!   client with the secret is served. Planted fault: `TransportFault::NoSecretCheck`.
//! - `bounded` (adopted from part d of `scen_d.py`): a client that never reads, through 600
//!   rounds of cursor, snapshot and diagnostics, keeps a queue within `CLIENT_QUEUE_LIMIT` and
//!   at most the latest of each; a flood of messages that are not replaced disconnects it. On
//!   TCP the same holds while the socket is full. Planted fault:
//!   `TransportFault::UnboundedQueue`.

mod common;

use oxilean_infoview::protocol::{
    ClientMessage, CursorSource, Diagnostic, Mode, Position, Range, ServerInfo, ServerMessage,
    PROTOCOL_VERSION,
};
use oxilean_infoview::snapshot_at;
use oxilean_infoview::transport::hub::{SECRET_REQUIRED, SECRET_WRONG};
use oxilean_infoview::transport::{
    listen_tcp, ClientEvent, Endpoint, Hub, HubConfig, Incoming, InfoviewClient, StreamClient,
    TransportFault, CLIENT_QUEUE_LIMIT,
};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(300);
/// How long a refused client waits for the end of its connection (the server closes it at
/// once; the planted fault never does).
const END_WAIT: Duration = Duration::from_secs(2);
const FILE: &str = "file:///work/A.lean";

fn hub(fault: Option<TransportFault>) -> (Hub, Receiver<Incoming>) {
    let mut config = HubConfig::new(
        ServerInfo::new("oxilean-test".to_string(), "0.1.7".to_string()),
        Mode::Lsp,
    );
    config.file_uri = Some(FILE.to_string());
    config.editor = Some("vscode".to_string());
    config.workspace_folders = vec!["file:///work".to_string()];
    config.fault = fault;
    Hub::new(config)
}

fn cursor(line: u32) -> ServerMessage {
    ServerMessage::Cursor {
        uri: FILE.to_string(),
        position: Position::new(line, 0, Some(0)),
        source: CursorSource::Editor,
    }
}

fn snapshot() -> ServerMessage {
    let file = common::elaborate("theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n");
    let snap = snapshot_at(&file, Position::lsp(1, 2)).for_file(FILE, 1);
    ServerMessage::Snapshot(Box::new(snap))
}

/// A diagnostics message of `items` diagnostics with `width`-byte messages.
fn diagnostics(generation: u64, items: usize, width: usize) -> ServerMessage {
    let at = Position::new(0, 0, Some(0));
    let one = Diagnostic::new(
        oxilean_infoview::protocol::Severity::Error,
        oxilean_infoview::protocol::Stage::Elaboration,
        "x".repeat(width),
        Range::new(at, at),
    );
    ServerMessage::Diagnostics {
        uri: FILE.to_string(),
        generation,
        items: vec![one; items],
    }
}

fn port_of(endpoint: &Endpoint) -> u16 {
    match endpoint {
        Endpoint::Tcp { port, .. } => *port,
        other => panic!("not TCP: {other:?}"),
    }
}

/// A raw TCP client: the lines it reads (as JSON values) until the server closes the
/// connection or `limit` passes.
struct Raw {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Raw {
    fn connect(port: u16) -> Raw {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|e| panic!("{e}"));
        let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
        let reader = BufReader::new(stream.try_clone().unwrap_or_else(|e| panic!("{e}")));
        Raw { stream, reader }
    }

    fn send(&mut self, line: &str) {
        let _ = self.stream.write_all(line.as_bytes());
        let _ = self.stream.write_all(b"\n");
    }

    /// The lines until the end of the connection (`true`) or until `limit` passes (`false`).
    fn read_until_end(&mut self, limit: Duration) -> (Vec<serde_json::Value>, bool) {
        let start = Instant::now();
        let mut out = Vec::new();
        let mut line = String::new();
        while start.elapsed() < limit {
            line.clear();
            match self.reader.read_line(&mut line) {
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
}

fn types(lines: &[serde_json::Value]) -> Vec<String> {
    lines
        .iter()
        .map(|v| v["type"].as_str().unwrap_or("?").to_string())
        .collect()
}

/// The secret scenario on a hub with `fault`; the violations of `secret-required`.
fn secret_scenario(fault: Option<TransportFault>) -> Vec<String> {
    let mut out = Vec::new();
    let (hub, incoming) = hub(fault);
    let listener = listen_tcp(&hub, 0).unwrap_or_else(|e| panic!("{e}"));
    let port = port_of(listener.endpoint());
    hub.broadcast(cursor(1));
    hub.broadcast(snapshot());
    // 1. `ready` without the secret.
    let mut a = Raw::connect(port);
    let (first, _) = a.read_until_end(QUIET);
    match first.first() {
        Some(c) if c["type"] == "connected" => {
            if !c["file_uri"].is_null()
                || !c["editor"].is_null()
                || c.get("workspace_folders").is_some()
            {
                out.push(format!(
                    "a pending client's connected names the session: {c}"
                ));
            }
            if c.get("instance").is_none() && c["server"]["name"] != "oxilean-test" {
                out.push(format!("connected lost the server's identity: {c}"));
            }
        }
        other => out.push(format!("no connected first: {other:?}")),
    }
    if first.len() > 1 {
        out.push(format!(
            "before ready a pending client got {:?}",
            types(&first)
        ));
    }
    hub.broadcast(cursor(2));
    a.send(r#"{"type":"ready","protocol_version":1}"#);
    let (lines, ended) = a.read_until_end(END_WAIT);
    if types(&lines) != ["error"] || lines[0]["message"] != SECRET_REQUIRED || !ended {
        out.push(format!(
            "ready without the secret: {:?} (ended {ended}), want one error and the end",
            types(&lines)
        ));
    }
    // 2. `navigate` and `set_cursor` of a client that never presented the secret.
    for line in [
        r#"{"type":"navigate","uri":"file:///etc/hosts","position":{"line":0,"character":0}}"#,
        r#"{"type":"set_cursor","uri":"file:///work/A.lean","position":{"line":0,"character":0}}"#,
        r#"this is not json"#,
    ] {
        let mut c = Raw::connect(port);
        let _ = c.read_until_end(QUIET);
        c.send(line);
        c.send(line);
        let (lines, ended) = c.read_until_end(END_WAIT);
        if types(&lines) != ["error"] || !ended {
            out.push(format!(
                "{line}: {:?} (ended {ended}), want one error and the end",
                types(&lines)
            ));
        }
    }
    if let Ok(m) = incoming.recv_timeout(QUIET) {
        out.push(format!(
            "a pending client's message reached the application: {m:?}"
        ));
    }
    // 3. Another secret.
    let mut w = Raw::connect(port);
    let _ = w.read_until_end(QUIET);
    w.send(&format!(
        r#"{{"type":"ready","secret":"{}"}}"#,
        "0".repeat(64)
    ));
    let (lines, ended) = w.read_until_end(END_WAIT);
    if types(&lines) != ["error"] || lines[0]["message"] != SECRET_WRONG || !ended {
        out.push(format!(
            "ready with another secret: {:?} (ended {ended})",
            types(&lines)
        ));
    }
    // 4. The secret: served, and its set_cursor reaches the application.
    let mut ok = StreamClient::connect_tcp(port, hub.secret()).unwrap_or_else(|e| panic!("{e}"));
    let _ = ok.recv_timeout(WAIT);
    let _ = ok.send(&ClientMessage::Ready {
        protocol_version: Some(PROTOCOL_VERSION),
        client: None,
        secret: None,
    });
    let mut got = Vec::new();
    while let Ok(ClientEvent::Message(m)) = ok.recv_timeout(QUIET) {
        got.push(m.type_name());
    }
    if got != ["connected", "cursor", "snapshot"] {
        out.push(format!("a client with the secret got {got:?}"));
    }
    let set = ClientMessage::SetCursor {
        uri: FILE.to_string(),
        position: Position::lsp(1, 0),
    };
    let _ = ok.send(&set);
    match incoming.recv_timeout(WAIT) {
        Ok(m) if m.message == set => {}
        other => out.push(format!("set_cursor with the secret: {other:?}")),
    }
    listener.shutdown();
    out
}

#[test]
fn tcp_needs_the_secret_of_the_record() {
    let out = secret_scenario(None);
    assert!(out.is_empty(), "[secret-required] {}", out.join("\n"));
}

#[test]
fn planted_fault_no_secret_check_is_caught() {
    let out = secret_scenario(Some(TransportFault::NoSecretCheck));
    assert!(!out.is_empty(), "[secret-required] not broken by the fault");
}

/// A client that never reads, registered in process: 600 rounds of cursor, snapshot and
/// diagnostics. Returns the queue's peak and its length at the end.
fn never_reading_in_process(fault: Option<TransportFault>) -> (usize, usize) {
    let (hub, _incoming) = hub(fault);
    let (id, _queue) = hub.register();
    let snap = snapshot();
    for round in 0..600u32 {
        hub.broadcast(cursor(round));
        hub.broadcast(snap.clone());
        hub.broadcast(diagnostics(u64::from(round), 1, 10));
    }
    let stats = hub
        .queue_stats(id)
        .unwrap_or_else(|| panic!("the client was dropped"));
    (stats.peak, stats.len)
}

#[test]
fn a_client_that_never_reads_keeps_the_latest_only() {
    let (peak, len) = never_reading_in_process(None);
    assert!(
        peak <= CLIENT_QUEUE_LIMIT && len <= 4,
        "[bounded] peak {peak}, length {len} (connected + latest cursor, snapshot, diagnostics)"
    );
}

#[test]
fn planted_fault_unbounded_queue_is_caught() {
    let (peak, _) = never_reading_in_process(Some(TransportFault::UnboundedQueue));
    assert!(
        peak > CLIENT_QUEUE_LIMIT,
        "[bounded] not broken: peak {peak}"
    );
}

#[test]
fn a_flood_that_is_not_replaced_disconnects_the_client() {
    let (hub, _incoming) = hub(None);
    let (id, queue) = hub.register();
    for i in 0..(CLIENT_QUEUE_LIMIT * 2) {
        hub.broadcast(ServerMessage::FileFocused {
            uri: format!("file:///work/F{i}.lean"),
        });
    }
    assert!(hub.queue_stats(id).is_none(), "[bounded] still connected");
    assert!(queue.is_closed(), "[bounded] the queue is not closed");
    assert_eq!(hub.client_count(), 0, "[bounded]");
}

/// A TCP client with the secret that stops reading. First large diagnostics are broadcast
/// until the socket is full (the writer is blocked: what waits stays put), then 200 rounds of
/// small diagnostics and cursors follow. Returns the peak queue length and whether the client
/// was still connected at the end. Deterministic: the second phase starts only once the
/// writer cannot take anything, so how fast the machine drains the socket does not matter.
fn never_reading_on_tcp(fault: Option<TransportFault>) -> (usize, bool) {
    let (hub, _incoming) = hub(fault);
    let listener = listen_tcp(&hub, 0).unwrap_or_else(|e| panic!("{e}"));
    let port = port_of(listener.endpoint());
    let mut raw = Raw::connect(port);
    let _ = raw.read_until_end(QUIET);
    let secret = hub.secret().unwrap_or_else(|| panic!("no secret"));
    raw.send(&format!(
        r#"{{"type":"ready","secret":"{}"}}"#,
        secret.expose()
    ));
    // Served only once the hub has read the `ready`: its answer is the full `connected`.
    // (Broadcasts to a still pending client are not queued at all.)
    let start = Instant::now();
    let mut served = false;
    while !served && start.elapsed() < WAIT {
        let (lines, _) = raw.read_until_end(QUIET);
        served = lines.iter().any(|l| l["type"] == "connected");
    }
    assert!(served, "the client with the secret was never served");
    while hub.queue_stats(1).is_none_or(|s| s.len > 0) && start.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(10));
    }
    let len = |hub: &Hub| hub.queue_stats(1).map(|s| s.len);
    // Phase 1: messages of about 200 KB until the writer is blocked on the full socket.
    let fill_deadline = Instant::now() + Duration::from_secs(60);
    let mut round = 0u64;
    let mut blocked = false;
    while !blocked && Instant::now() < fill_deadline {
        hub.broadcast(diagnostics(round, 100, 2_000));
        round += 1;
        let Some(before) = len(&hub) else {
            panic!("[bounded] the client was dropped while the socket filled (round {round})");
        };
        // Blocked: what waits has not shrunk over five looks, one second in all (a slow but
        // moving writer would have taken a message in that time).
        if before > 0 {
            blocked = (0..5).all(|_| {
                std::thread::sleep(Duration::from_millis(200));
                len(&hub).is_some_and(|after| after >= before)
            });
        }
    }
    assert!(blocked, "the socket never filled after {round} rounds");
    // Phase 2: the writer takes nothing more; every message waits or replaces one.
    for i in 0..200u64 {
        hub.broadcast(diagnostics(round + i, 1, 10));
        hub.broadcast(cursor(i as u32));
    }
    let stats = hub.queue_stats(1);
    let connected = stats.is_some();
    let peak = stats.map_or(0, |s| s.peak);
    drop(raw);
    listener.shutdown();
    (peak, connected)
}

#[test]
fn a_tcp_client_that_stops_reading_stays_bounded() {
    let (peak, connected) = never_reading_on_tcp(None);
    assert!(connected, "[bounded] the client was dropped (peak {peak})");
    assert!(peak <= 3, "[bounded] peak {peak}");
}

#[test]
fn planted_fault_unbounded_queue_on_tcp_is_caught() {
    let (peak, connected) = never_reading_on_tcp(Some(TransportFault::UnboundedQueue));
    assert!(
        connected,
        "the client was dropped, so the fault was not measured (peak {peak})"
    );
    assert!(
        peak > CLIENT_QUEUE_LIMIT,
        "[bounded] not broken: peak {peak}"
    );
}
