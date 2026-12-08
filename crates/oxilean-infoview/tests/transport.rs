//! Gate G-c: the transports. A TCP server and a Unix-socket server with two clients each, and
//! the in-process client: `Connected` first, `Ready` answered with the last cursor, snapshot and
//! diagnostics, broadcasts reach every client, a client that disconnects is dropped without
//! disturbing the others, client messages reach the application, malformed lines and other
//! protocol versions are answered with `Error`. Discovery: the endpoint file round-trips with
//! user-only permissions and leads a client to the server.
//!
//! Expectations (named in the failures): `connected-first`, `ready-answered`, `broadcast`,
//! `disconnect`, `incoming`, `errors`, `discovery`, `closed-forgotten`. Planted fault: the hub does not send
//! `Connected` on accept (`TransportFault::NoConnectedOnAccept`), which must break
//! `connected-first` on every transport; the hub replays a closed file
//! (`TransportFault::ReplayClosedFile`), which must break `closed-forgotten`.

mod common;

use oxilean_infoview::protocol::{
    ClientMessage, CursorSource, Mode, Position, ServerInfo, ServerInstance, ServerMessage,
    PROTOCOL_VERSION,
};
use oxilean_infoview::snapshot_at;
use oxilean_infoview::transport::{
    discovery, listen_tcp, ClientEvent, Hub, HubConfig, InProcessClient, InfoviewClient,
    StreamClient, TransportFault,
};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(200);
/// The wait for `Connected` of a server that works (it sends `Connected` at once; the margin
/// is for a loaded machine). Production clients wait `CONNECTED_WAIT` (5 s).
const CONNECTED_WAIT_TEST: Duration = Duration::from_secs(2);
/// The wait for `Connected` where it is known not to come (the planted fault): short, so the
/// fault test does not sit out the production wait once per client and transport.
const CONNECTED_WAIT_MISSING: Duration = Duration::from_millis(300);

fn server_info() -> ServerInfo {
    ServerInfo::new("oxilean-test".to_string(), "0.1.7".to_string())
}

fn hub(fault: Option<TransportFault>) -> (Hub, Receiver<oxilean_infoview::transport::Incoming>) {
    let mut config = HubConfig::new(server_info(), Mode::Standalone);
    config.file_uri = Some("file:///work/A.lean".to_string());
    config.fault = fault;
    Hub::new(config)
}

/// A scratch directory below the temporary directory, short enough for a socket path.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oxiv-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // Private (0700): the server refuses a directory other users can open.
    if let Err(e) = oxilean_infoview::transport::discovery::ensure_private_dir(&dir) {
        panic!("{}: {e}", dir.display());
    }
    dir
}

fn next(client: &dyn InfoviewClient, timeout: Duration) -> Option<ClientEvent> {
    client.recv_timeout(timeout).ok()
}

fn cursor_message() -> ServerMessage {
    ServerMessage::Cursor {
        uri: "file:///work/A.lean".to_string(),
        position: Position::new(1, 2, Some(10)),
        source: CursorSource::Keyboard,
    }
}

fn snapshot_message() -> ServerMessage {
    let file = common::elaborate("theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n");
    let snap = snapshot_at(&file, Position::lsp(1, 2)).for_file("file:///work/A.lean", 1);
    ServerMessage::Snapshot(Box::new(snap))
}

/// A violation of a named expectation.
fn v(out: &mut Vec<(&'static str, String)>, expectation: &'static str, detail: String) {
    out.push((expectation, detail));
}

fn is_message(e: &Option<ClientEvent>, ty: &str) -> bool {
    matches!(e, Some(ClientEvent::Message(m)) if m.type_name() == ty)
}

fn wait_for_clients(hub: &Hub, n: usize) -> bool {
    let start = Instant::now();
    while start.elapsed() < WAIT {
        if hub.client_count() == n {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// The whole scenario on two clients made by `connect` (TCP, Unix or in-process). On TCP
/// (`pending`) the clients are served only after their `Ready` with the secret: their
/// `Connected` names no file, and the `Ready` is answered with the file in focus.
fn scenario(
    transport: &str,
    connected_wait: Duration,
    hub: &Hub,
    incoming: &Receiver<oxilean_infoview::transport::Incoming>,
    connect: &dyn Fn() -> Box<dyn InfoviewClient>,
    pending: bool,
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let mut a = connect();
    let mut b = connect();
    let want_file = (!pending).then_some("file:///work/A.lean");
    // Connected first, at once, before anything was asked.
    for (who, c) in [("a", &a), ("b", &b)] {
        let first = next(c.as_ref(), connected_wait);
        match &first {
            Some(ClientEvent::Message(ServerMessage::Connected {
                protocol_version,
                server,
                file_uri,
                mode,
                ..
            })) => {
                if *protocol_version != PROTOCOL_VERSION
                    || server.name != "oxilean-test"
                    || file_uri.as_deref() != want_file
                    || *mode != Mode::Standalone
                {
                    v(
                        &mut out,
                        "connected-first",
                        format!("{transport} {who}: {first:?}"),
                    );
                }
            }
            other => v(
                &mut out,
                "connected-first",
                format!("{transport} {who}: first event {other:?}"),
            ),
        }
    }
    if !wait_for_clients(hub, 2) {
        v(
            &mut out,
            "broadcast",
            format!("{transport}: {} clients", hub.client_count()),
        );
    }
    if pending {
        // The secret (put into `ready` by the stream client) makes the server serve them.
        for (who, c) in [("a", &mut a), ("b", &mut b)] {
            let _ = c.send(&ClientMessage::Ready {
                protocol_version: Some(PROTOCOL_VERSION),
                client: None,
                secret: None,
            });
            // The answer: a second, full `connected` naming the file in focus.
            let got = next(c.as_ref(), WAIT);
            let full = matches!(
                &got,
                Some(ClientEvent::Message(ServerMessage::Connected { file_uri: Some(f), .. }))
                    if f == "file:///work/A.lean"
            );
            if !full {
                v(
                    &mut out,
                    "secret-accepted",
                    format!("{transport} {who}: after ready with the secret {got:?}"),
                );
            }
        }
    }
    // Broadcast reaches both.
    let cursor = cursor_message();
    let snapshot = snapshot_message();
    hub.broadcast(cursor.clone());
    hub.broadcast(snapshot.clone());
    for (who, c) in [("a", &a), ("b", &b)] {
        let e1 = next(c.as_ref(), WAIT);
        let e2 = next(c.as_ref(), WAIT);
        if e1 != Some(ClientEvent::Message(cursor.clone()))
            || e2 != Some(ClientEvent::Message(snapshot.clone()))
        {
            v(
                &mut out,
                "broadcast",
                format!("{transport} {who}: {e1:?} / {e2:?}"),
            );
        }
    }
    // Ready is answered with the last cursor and snapshot, to the asking client only.
    if let Err(e) = a.send(&ClientMessage::Ready {
        protocol_version: Some(PROTOCOL_VERSION),
        client: Some("test".to_string()),
        secret: None,
    }) {
        v(
            &mut out,
            "ready-answered",
            format!("{transport}: send: {e}"),
        );
    }
    let r1 = next(a.as_ref(), WAIT);
    let r2 = next(a.as_ref(), WAIT);
    if r1 != Some(ClientEvent::Message(cursor.clone()))
        || r2 != Some(ClientEvent::Message(snapshot.clone()))
    {
        v(
            &mut out,
            "ready-answered",
            format!("{transport}: {r1:?} / {r2:?}"),
        );
    }
    if let Some(extra) = next(b.as_ref(), QUIET) {
        v(
            &mut out,
            "ready-answered",
            format!("{transport}: b got {extra:?}"),
        );
    }
    // A client message reaches the application, with the sender's id.
    let set = ClientMessage::SetCursor {
        uri: "file:///work/A.lean".to_string(),
        position: Position::lsp(3, 1),
    };
    if let Err(e) = a.send(&set) {
        v(&mut out, "incoming", format!("{transport}: send: {e}"));
    }
    match incoming.recv_timeout(WAIT) {
        Ok(inc) if inc.message == set => {}
        other => v(&mut out, "incoming", format!("{transport}: {other:?}")),
    }
    // Another protocol version: an error.
    let _ = a.send(&ClientMessage::Ready {
        protocol_version: Some(PROTOCOL_VERSION + 1),
        client: None,
        secret: None,
    });
    if !is_message(&next(a.as_ref(), WAIT), "error") {
        v(
            &mut out,
            "errors",
            format!("{transport}: no error for another version"),
        );
    }
    // One client disconnects: it is dropped, the other still gets broadcasts.
    drop(b);
    if !wait_for_clients(hub, 1) {
        v(
            &mut out,
            "disconnect",
            format!(
                "{transport}: {} clients after a disconnect",
                hub.client_count()
            ),
        );
    }
    let focus = ServerMessage::FileFocused {
        uri: "file:///work/B.lean".to_string(),
    };
    hub.broadcast(focus.clone());
    let got = next(a.as_ref(), WAIT);
    if got != Some(ClientEvent::Message(focus)) {
        v(
            &mut out,
            "disconnect",
            format!("{transport}: after a disconnect a got {got:?}"),
        );
    }
    drop(a);
    if !wait_for_clients(hub, 0) {
        v(
            &mut out,
            "disconnect",
            format!("{transport}: {} clients at the end", hub.client_count()),
        );
    }
    out
}

fn assert_clean(out: &[(&'static str, String)]) {
    let text: Vec<String> = out.iter().map(|(e, d)| format!("[{e}] {d}")).collect();
    assert!(out.is_empty(), "{}", text.join("\n"));
}

/// The wait for `Connected` in a scenario with `fault`.
fn connected_wait(fault: Option<TransportFault>) -> Duration {
    if fault == Some(TransportFault::NoConnectedOnAccept) {
        CONNECTED_WAIT_MISSING
    } else {
        CONNECTED_WAIT_TEST
    }
}

fn tcp_scenario(fault: Option<TransportFault>) -> Vec<(&'static str, String)> {
    let (hub, incoming) = hub(fault);
    let listener = match listen_tcp(&hub, 0) {
        Ok(l) => l,
        Err(e) => panic!("listen: {e}"),
    };
    let port = match listener.endpoint() {
        discovery::Endpoint::Tcp { port, .. } => *port,
        other => panic!("{other:?}"),
    };
    let out = scenario(
        "tcp",
        connected_wait(fault),
        &hub,
        &incoming,
        &|| match StreamClient::connect_tcp(port, hub.secret()) {
            Ok(c) => Box::new(c),
            Err(e) => panic!("connect: {e}"),
        },
        true,
    );
    listener.shutdown();
    out
}

#[cfg(unix)]
fn unix_scenario(fault: Option<TransportFault>, name: &str) -> Vec<(&'static str, String)> {
    let dir = scratch(name);
    let path = dir.join("s.sock");
    let (hub, incoming) = hub(fault);
    let listener = match oxilean_infoview::transport::listen_unix(&hub, &path) {
        Ok(l) => l,
        Err(e) => panic!("listen {}: {e}", path.display()),
    };
    let out = scenario(
        "unix",
        connected_wait(fault),
        &hub,
        &incoming,
        &|| match StreamClient::connect_unix(&path) {
            Ok(c) => Box::new(c),
            Err(e) => panic!("connect: {e}"),
        },
        false,
    );
    listener.shutdown();
    let mut out = out;
    if path.exists() {
        v(
            &mut out,
            "disconnect",
            "the socket file outlived the server".to_string(),
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn in_process_scenario(fault: Option<TransportFault>) -> Vec<(&'static str, String)> {
    let (hub, incoming) = hub(fault);
    let h = hub.clone();
    scenario(
        "in-process",
        connected_wait(fault),
        &hub,
        &incoming,
        &move || Box::new(InProcessClient::connect(&h)),
        false,
    )
}

#[test]
fn tcp_two_clients() {
    assert_clean(&tcp_scenario(None));
}

#[cfg(unix)]
#[test]
fn unix_two_clients() {
    assert_clean(&unix_scenario(None, "unix"));
}

#[test]
fn in_process_two_clients() {
    assert_clean(&in_process_scenario(None));
}

#[test]
fn planted_no_connected_is_caught() {
    let fault = Some(TransportFault::NoConnectedOnAccept);
    let mut runs = vec![
        ("tcp", tcp_scenario(fault)),
        ("in-process", in_process_scenario(fault)),
    ];
    #[cfg(unix)]
    runs.push(("unix", unix_scenario(fault, "fault")));
    for (name, out) in runs {
        assert!(
            out.iter().any(|(e, _)| *e == "connected-first"),
            "{name}: connected-first not broken: {out:?}"
        );
    }
}

#[test]
fn planted_ignore_ready_is_caught() {
    let out = tcp_scenario(Some(TransportFault::IgnoreReady));
    assert!(
        out.iter().any(|(e, _)| *e == "ready-answered"),
        "ready-answered not broken: {out:?}"
    );
}

/// A closed file is forgotten: the clients get `file_closed`, and a client that connects (or
/// sends `Ready`) later gets no cursor, snapshot or diagnostics of it, and no longer sees it as
/// the file in focus; another file's messages are still replayed. Expectation:
/// `closed-forgotten`.
fn closed_file_scenario(fault: Option<TransportFault>) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let (hub, _incoming) = hub(fault);
    let other = ServerMessage::Diagnostics {
        uri: "file:///work/B.lean".to_string(),
        generation: 3,
        items: Vec::new(),
    };
    hub.broadcast(cursor_message());
    hub.broadcast(snapshot_message());
    hub.broadcast(other.clone());
    let early = InProcessClient::connect(&hub);
    let _ = next(&early, WAIT); // connected
    let closed = ServerMessage::FileClosed {
        uri: "file:///work/A.lean".to_string(),
    };
    hub.broadcast(closed.clone());
    let got = next(&early, WAIT);
    if got != Some(ClientEvent::Message(closed)) {
        v(
            &mut out,
            "closed-forgotten",
            format!("a connected client got {got:?} instead of file_closed"),
        );
    }
    let mut late = InProcessClient::connect(&hub);
    match next(&late, WAIT) {
        Some(ClientEvent::Message(ServerMessage::Connected { file_uri, .. })) => {
            if file_uri.is_some() {
                v(
                    &mut out,
                    "closed-forgotten",
                    format!("connected still names {file_uri:?} as the file in focus"),
                );
            }
        }
        e => v(
            &mut out,
            "closed-forgotten",
            format!("no connected first: {e:?}"),
        ),
    }
    if late
        .send(&ClientMessage::Ready {
            protocol_version: Some(PROTOCOL_VERSION),
            client: None,
            secret: None,
        })
        .is_err()
    {
        v(&mut out, "closed-forgotten", "ready not sent".to_string());
    }
    let mut replayed = Vec::new();
    while let Some(ClientEvent::Message(m)) = next(&late, QUIET) {
        replayed.push(m);
    }
    if replayed != vec![other] {
        let names: Vec<&str> = replayed.iter().map(|m| m.type_name()).collect();
        v(
            &mut out,
            "closed-forgotten",
            format!("ready after file_closed replayed {names:?}, want only B's diagnostics"),
        );
    }
    out
}

#[test]
fn closed_file_is_forgotten() {
    assert_clean(&closed_file_scenario(None));
}

#[test]
fn planted_replay_closed_file_is_caught() {
    let out = closed_file_scenario(Some(TransportFault::ReplayClosedFile));
    assert!(
        out.iter().any(|(e, _)| *e == "closed-forgotten"),
        "closed-forgotten not broken: {out:?}"
    );
}

/// A trusted client (the Unix socket) that sends lines that are not messages gets an `error`
/// for each and keeps its connection. (A pending TCP client is refused instead:
/// `tests/side_channel_guard.rs`.)
#[cfg(unix)]
#[test]
fn malformed_line_is_answered_with_an_error() {
    use std::io::{BufRead, BufReader, Write};
    let dir = scratch("malformed");
    let path = dir.join("s.sock");
    let (hub, _incoming) = hub(None);
    let listener = match oxilean_infoview::transport::listen_unix(&hub, &path) {
        Ok(l) => l,
        Err(e) => panic!("{e}"),
    };
    let mut raw = match std::os::unix::net::UnixStream::connect(&path) {
        Ok(s) => s,
        Err(e) => panic!("[errors] {e}"),
    };
    let _ = raw.set_read_timeout(Some(WAIT));
    let mut reader = BufReader::new(match raw.try_clone() {
        Ok(s) => s,
        Err(e) => panic!("{e}"),
    });
    let mut line = String::new();
    let _ = reader.read_line(&mut line);
    assert!(
        line.starts_with("{\"type\":\"connected\""),
        "[connected-first] {line}"
    );
    let _ = raw.write_all(b"this is not json\n{\"type\":\"jump\"}\n");
    for _ in 0..2 {
        line.clear();
        let _ = reader.read_line(&mut line);
        assert!(line.starts_with("{\"type\":\"error\""), "[errors] {line}");
    }
    listener.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discovery_file_round_trip_and_connect() {
    let dir = scratch("disc").join("oxilean");
    let instance = ServerInstance::current();
    let mut config = HubConfig::new(server_info(), Mode::Lsp);
    config.instance = Some(instance);
    let (hub, _incoming) = Hub::new(config);
    let record = discovery::DiscoveryRecord::new(
        server_info(),
        instance,
        vec!["file:///work".to_string()],
        discovery::Endpoint::Tcp {
            host: "127.0.0.1".to_string(),
            port: 0,
        },
    );
    let listener = match oxilean_infoview::transport::listen_and_publish(&hub, &dir, &record) {
        Ok(l) => l,
        Err(e) => panic!("[discovery] {e}"),
    };
    let file = discovery::record_file(&dir, instance.pid);
    let read = match discovery::read_record(&file) {
        Ok(r) => r,
        Err(e) => panic!("[discovery] {e}"),
    };
    assert_eq!(&read.endpoint, listener.endpoint(), "[discovery]");
    assert_eq!(read.instance(), instance, "[discovery]");
    assert_eq!(read.protocol_version, PROTOCOL_VERSION, "[discovery]");
    assert_eq!(read.workspace_folders, vec!["file:///work".to_string()]);
    #[cfg(unix)]
    {
        let mode = |p: &std::path::Path| discovery::mode_of(p).unwrap_or(0);
        assert_eq!(mode(&dir), 0o700, "[discovery] directory mode");
        assert_eq!(mode(&file), 0o600, "[discovery] file mode");
        assert!(
            matches!(read.endpoint, discovery::Endpoint::Unix { .. }),
            "[discovery] Unix prefers the socket: {:?}",
            read.endpoint
        );
        if let discovery::Endpoint::Unix { path } = &read.endpoint {
            assert_eq!(
                mode(path) & 0o077,
                0,
                "[discovery] socket mode {:o}",
                mode(path)
            );
        }
    }
    let client = match StreamClient::connect_discovered(&dir) {
        Ok(c) => c,
        Err(e) => panic!("[discovery] {e}"),
    };
    assert!(
        is_message(&next(&client, WAIT), "connected"),
        "[connected-first]"
    );
    client.close();
    listener.shutdown();
    assert!(!file.exists(), "[discovery] the record outlived its server");
    // A file naming another start time of the same process id is left alone.
    let other = discovery::DiscoveryRecord {
        started_at_ms: instance.started_at_ms.wrapping_add(1),
        ..record
    };
    if let Err(e) = discovery::write_record(&dir, &other) {
        panic!("[discovery] {e}");
    }
    assert_eq!(
        discovery::remove_record_if_ours(&dir, instance).ok(),
        Some(false),
        "[discovery]"
    );
    assert!(file.exists(), "[discovery]");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap_or(&dir));
}

#[test]
fn discovery_refuses_long_socket_paths_and_remote_hosts() {
    let long = PathBuf::from("/").join("x".repeat(200));
    assert!(discovery::socket_path(&long, 1).is_err(), "[discovery]");
    let remote = discovery::Endpoint::Tcp {
        host: "192.0.2.1".to_string(),
        port: 1,
    };
    assert!(StreamClient::connect(&remote).is_err(), "[discovery]");
    let missing = scratch("missing");
    let err = StreamClient::connect_discovered(&missing)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        err.contains("no infoview server found"),
        "[discovery] {err}"
    );
    let _ = std::fs::remove_dir_all(&missing);
}

/// A discovery directory that other users can open is refused before any listener starts: no
/// TCP fallback either, since the record holding its secret could not be written there.
#[cfg(unix)]
#[test]
fn a_shared_directory_starts_no_listener() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("oxl-shared-listen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|e| panic!("{e}"));
    let (hub, _rx) = hub(None);
    let result = oxilean_infoview::transport::listen_in(&hub, &dir);
    let mode = std::fs::metadata(&dir).map_or(0, |m| m.permissions().mode() & 0o777);
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Ok(l) => panic!("a listener started: {:?}", l.endpoint()),
        Err(e) => assert!(e.to_string().contains("other users"), "{e}"),
    }
    assert_eq!(mode, 0o755, "the directory's mode was changed");
}
