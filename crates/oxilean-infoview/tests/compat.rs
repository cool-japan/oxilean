//! G-c (step 2k): the compatibility rule on real streams. A "newer server" (a raw TCP socket
//! writing lines by hand) mixes an unknown message type, unknown fields and an unknown
//! enumeration value between known lines; the client yields every known message in order and
//! names each unknown part, and never disconnects. A newer client sends an unknown message type
//! to a real hub: one `error` names it, the connection stays. Every golden line decodes by the
//! rule with nothing unknown. The planted fault `DecodeFault::UnknownTypeFatal` must break the
//! stream check.

mod data_gate;
use oxilean_infoview::protocol::compat::DecodeFault;
use oxilean_infoview::protocol::{
    decode_client_line, decode_server_line, CursorSource, Decoded, Mode, ServerInfo, ServerMessage,
    Unknown,
};
use oxilean_infoview::transport::{
    listen_tcp, ClientEvent, ClientOptions, Endpoint, Hub, HubConfig, InfoviewClient, StreamClient,
};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);

fn golden(name: &str) -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(str::to_string)
        .collect()
}

/// The golden line of message type `ty`.
fn golden_of(ty: &str) -> String {
    golden("messages.jsonl")
        .into_iter()
        .find(|l| l.contains(&format!("\"type\":\"{ty}\"")))
        .unwrap_or_else(|| panic!("no golden {ty}"))
}

/// The stream of a newer server: known lines with unknown parts, and unknown types between.
fn newer_stream() -> Vec<String> {
    let connected = golden_of("connected").replacen('{', "{\"x_new\":[1,2],", 1);
    vec![
        connected,
        "{\"type\":\"progress\",\"percent\":40}".to_string(),
        "{\"type\":\"cursor\",\"uri\":\"file:///work/Example.lean\",\"position\":{\"line\":2,\"character\":2,\"byte\":73},\"source\":\"telepathy\",\"color\":\"red\"}".to_string(),
        golden_of("snapshot"),
        "{\"type\":\"progress\",\"percent\":80}".to_string(),
        golden_of("file_focused"),
    ]
}

/// Serves `lines` to the first connection, then keeps it open for `hold`.
fn raw_server(lines: Vec<String>, hold: Duration) -> (u16, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let handle = std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            for l in lines {
                let _ = s.write_all(format!("{l}\n").as_bytes());
            }
            let _ = s.flush();
            std::thread::sleep(hold);
        }
    });
    (port, handle)
}

/// The stream check: `Err` names what went wrong.
fn check_stream(fault: Option<DecodeFault>) -> Result<(), String> {
    let (port, server) = raw_server(newer_stream(), Duration::from_millis(1500));
    let endpoint = Endpoint::Tcp {
        host: "127.0.0.1".to_string(),
        port,
    };
    let client = StreamClient::connect_with(
        &endpoint,
        ClientOptions {
            fault,
            ..ClientOptions::default()
        },
    )
    .map_err(|e| e.to_string())?;
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    let mut bad = Vec::new();
    let deadline = Instant::now() + WAIT;
    while known.len() < 4 {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            bad.push("timed out".to_string());
            break;
        };
        match client.recv_timeout(left) {
            Ok(ClientEvent::Message(m)) => {
                if let ServerMessage::Cursor { source, .. } = &m {
                    if *source != CursorSource::Unknown {
                        bad.push(format!("cursor source shown as {source:?}"));
                    }
                }
                known.push(m.type_name().to_string());
            }
            Ok(ClientEvent::Unknown(u)) => unknown.push(u),
            Ok(ClientEvent::Malformed(e)) => bad.push(format!("malformed: {e}")),
            Ok(ClientEvent::Disconnected) | Err(_) => {
                bad.push("disconnected".to_string());
                break;
            }
        }
    }
    let _ = server.join();
    if known != ["connected", "cursor", "snapshot", "file_focused"] {
        bad.push(format!("known messages {known:?}"));
    }
    let want = [
        Unknown::Field("connected.x_new".to_string()),
        Unknown::MessageType("progress".to_string()),
        Unknown::Field("cursor.color".to_string()),
        Unknown::Value {
            path: "cursor.source".to_string(),
            value: "telepathy".to_string(),
        },
        Unknown::MessageType("progress".to_string()),
    ];
    if unknown != want {
        bad.push(format!("unknown parts {unknown:?}"));
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(bad.join("\n"))
    }
}

#[test]
fn newer_server_stream_is_followed_and_named() {
    if crate::data_gate::absent() {
        return;
    }
    if let Err(e) = check_stream(None) {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_unknown_type_fatal_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    assert!(
        check_stream(Some(DecodeFault::UnknownTypeFatal)).is_err(),
        "the stream check passed with an unknown type treated as fatal"
    );
}

#[test]
fn newer_client_message_gets_one_error_and_the_connection_stays() {
    let mut config = HubConfig::new(
        ServerInfo::new("oxilean-test".to_string(), "0.1.7".to_string()),
        Mode::Lsp,
    );
    config.file_uri = Some("file:///work/A.lean".to_string());
    let (hub, _incoming) = Hub::new(config);
    // A cursor to replay as the answer to `ready`.
    hub.broadcast(ServerMessage::Cursor {
        uri: "file:///work/A.lean".to_string(),
        position: oxilean_infoview::protocol::Position::lsp(1, 1),
        source: CursorSource::Editor,
    });
    let listener = listen_tcp(&hub, 0).unwrap_or_else(|e| panic!("{e}"));
    let port = match listener.endpoint() {
        Endpoint::Tcp { port, .. } => *port,
        other => panic!("{other:?}"),
    };
    let mut raw =
        std::net::TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|e| panic!("{e}"));
    let _ = raw.set_read_timeout(Some(Duration::from_millis(700)));
    let mut reader = BufReader::new(raw.try_clone().unwrap_or_else(|e| panic!("{e}")));
    // On TCP the client first presents the secret of the record (a pending client is refused
    // on anything else); its `ready` carries a field of a newer version too.
    let secret = hub.secret().unwrap_or_else(|| panic!("no secret"));
    let first = format!(
        "{{\"type\":\"ready\",\"protocol_version\":1,\"client\":\"newer\",\"wants\":[\"x\"],\"secret\":\"{}\"}}",
        secret.expose()
    );
    let mut lines = Vec::new();
    let mut l = String::new();
    raw.write_all(format!("{first}\n").as_bytes())
        .unwrap_or_else(|e| panic!("{e}"));
    // Its answer is read before the next lines, so the second replay cannot replace the first
    // in the client's queue (a newer cursor replaces an unread one).
    while !lines
        .iter()
        .any(|x: &String| x.contains("\"type\":\"cursor\""))
        && reader.read_line(&mut l).map(|n| n > 0).unwrap_or(false)
    {
        lines.push(std::mem::take(&mut l));
    }
    for line in [
        "{\"type\":\"subscribe\",\"topic\":\"x\"}",
        "{\"type\":\"subscribe\",\"topic\":\"y\"}",
        "{\"type\":\"ready\",\"protocol_version\":1,\"client\":\"newer\",\"wants\":[\"x\"]}",
    ] {
        raw.write_all(format!("{line}\n").as_bytes())
            .unwrap_or_else(|e| panic!("{e}"));
    }
    while reader.read_line(&mut l).map(|n| n > 0).unwrap_or(false) {
        lines.push(std::mem::take(&mut l));
    }
    listener.shutdown();
    let types: Vec<String> = lines
        .iter()
        .filter_map(|l| match decode_server_line(l) {
            Decoded::Message { message, .. } => Some(message.type_name().to_string()),
            _ => None,
        })
        .collect();
    let errors: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains("\"type\":\"error\""))
        .collect();
    assert_eq!(errors.len(), 1, "{lines:?}");
    assert!(errors[0].contains("subscribe"), "{}", errors[0]);
    // `connected` on accept, the answer to the first `ready` (the full `connected`, the cursor),
    // one error for both unknown lines, then the cursor again: the answer to the `ready` sent
    // after them (the connection stayed).
    assert_eq!(
        types,
        ["connected", "connected", "cursor", "error", "cursor"],
        "{types:?}"
    );
}

#[test]
fn golden_lines_have_nothing_unknown() {
    if crate::data_gate::absent() {
        return;
    }
    let mut bad = Vec::new();
    for l in golden("messages.jsonl") {
        let unknown = match (decode_server_line(&l), decode_client_line(&l)) {
            (Decoded::Message { unknown, .. }, _) | (_, Decoded::Message { unknown, .. }) => {
                unknown
            }
            (a, b) => {
                bad.push(format!("{l}: {a:?} / {b:?}"));
                continue;
            }
        };
        if !unknown.is_empty() {
            bad.push(format!("{l}: {unknown:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A later version's effect-flow graph, an earlier draft's slot states and unknown node kinds,
/// outcomes and scopes decode as `unknown` (named by the decoder), never as an error or a guess.
#[test]
fn flow_slots_from_other_versions_decode_as_unknown() {
    if crate::data_gate::absent() {
        return;
    }
    use oxilean_infoview::protocol::{
        DataFlowSlot, EffectFlowSlot, FlowNodeKind, FlowOutcome, FlowScope, NotApplicableReason,
    };
    let effect: EffectFlowSlot = serde_json::from_str(
        r#"{"state":"present","dag":{"nodes":[{"id":0}],"edges":[]},"current":{"node":0}}"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(effect, EffectFlowSlot::Unknown);
    // Planted fault: a strict copy of the slot without the `unknown` fallback rejects the same
    // line (the check above depends on the fallback, not on luck).
    #[derive(serde::Deserialize, Debug)]
    #[serde(tag = "state", rename_all = "snake_case")]
    #[allow(dead_code)]
    enum StrictEffectSlot {
        NotApplicable { reason: String },
        Unsupported { construct: String, cause: String },
    }
    assert!(serde_json::from_str::<StrictEffectSlot>(
        r#"{"state":"present","dag":{"nodes":[{"id":0}],"edges":[]},"current":{"node":0}}"#
    )
    .is_err());
    for old in [
        r#"{"state":"not_yet_produced","message":"data flow: arrives in wave T3"}"#,
        r#"{"state":"produced","dag":{"nodes":[],"edges":[]}}"#,
    ] {
        let data: DataFlowSlot = serde_json::from_str(old).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(data, DataFlowSlot::Unknown, "{old}");
        let effect: EffectFlowSlot = serde_json::from_str(old).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(effect, EffectFlowSlot::Unknown, "{old}");
    }
    let reason: NotApplicableReason =
        serde_json::from_str(r#""while_loop""#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(reason, NotApplicableReason::Unknown);
    let kind: FlowNodeKind =
        serde_json::from_str(r#""monad_bind""#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(kind, FlowNodeKind::Unknown);
    let outcome: FlowOutcome = serde_json::from_str(r#"{"outcome":"compiled","how":"x"}"#)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(outcome, FlowOutcome::Unknown);
    let scope: FlowScope =
        serde_json::from_str(r#"{"scope":"do_block"}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(scope, FlowScope::Unknown);
    // The decoder names the unknown slot state in a snapshot line.
    let line = golden_of("snapshot").replacen(
        r#""effect_flow":{"reason":"no_do_block","state":"not_applicable"}"#,
        r#""effect_flow":{"state":"present","dag":{}}"#,
        1,
    );
    let line = if line.contains(r#""state":"present","dag":{}"#) {
        line
    } else {
        golden_of("snapshot").replacen(
            r#""effect_flow":{"state":"not_applicable","reason":"no_do_block"}"#,
            r#""effect_flow":{"state":"present","dag":{}}"#,
            1,
        )
    };
    assert!(
        line.contains(r#""state":"present","dag":{}"#),
        "the example has no effect slot to replace"
    );
    match oxilean_infoview::protocol::compat::decode_server_line(&line) {
        oxilean_infoview::protocol::compat::Decoded::Message { unknown, .. } => assert_eq!(
            unknown,
            vec![oxilean_infoview::protocol::compat::Unknown::Value {
                path: "snapshot.block.effect_flow.state".to_string(),
                value: "present".to_string(),
            }]
        ),
        other => panic!("{other:?}"),
    }
}
