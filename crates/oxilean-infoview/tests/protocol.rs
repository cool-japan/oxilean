//! Gate G-a: every protocol message round-trips, and the messages equal the golden JSON lines
//! (`tests/golden/`). On a mismatch the actual lines are written below `std::env::temp_dir()`
//! and the failure names the file; regenerate with
//! `cargo run -p oxilean-infoview --example regen_goldens -- crates/oxilean-infoview/tests/golden`.
//!
//! Expectations (named in the failures): `golden-messages`, `golden-snapshots`, `round-trip`,
//! `coverage` (an example of every message type), `casing` (every key and enum value is
//! `snake_case`), `protocol-md` (`PROTOCOL.md` shows every example line), `decode` (edge
//! cases). The planted fault `golden_mismatch_is_caught` changes one field and must break
//! `golden-messages`.

mod common;
mod data_gate;
#[path = "support/golden_build.rs"]
mod golden_build;

use golden_build::{example_messages, flow_lines, snapshot_lines};
use oxilean_infoview::protocol::{
    decode_line, encode_line, ClientMessage, DataFlowSlot, EffectFlowSlot, ServerMessage, Signature,
};
use serde_json::Value;
use std::path::PathBuf;

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn golden_lines(name: &str) -> Vec<String> {
    let path = golden_path(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(str::to_string)
        .collect()
}

/// Compares `actual` with the golden file `name`; the differences, with the actual lines saved
/// below the temporary directory.
fn compare_golden(name: &str, actual: &[String]) -> Vec<String> {
    let golden = golden_lines(name);
    let mut out = Vec::new();
    if golden.len() != actual.len() {
        out.push(format!(
            "{} golden lines, {} actual",
            golden.len(),
            actual.len()
        ));
    }
    for (i, (g, a)) in golden.iter().zip(actual).enumerate() {
        if g != a {
            let at = g
                .bytes()
                .zip(a.bytes())
                .position(|(x, y)| x != y)
                .unwrap_or(g.len().min(a.len()));
            let from = at.saturating_sub(60);
            out.push(format!(
                "line {}: differs at byte {at}: golden …{}… actual …{}…",
                i + 1,
                g.get(from..(at + 60).min(g.len())).unwrap_or_default(),
                a.get(from..(at + 60).min(a.len())).unwrap_or_default()
            ));
        }
    }
    if !out.is_empty() {
        let dir = std::env::temp_dir().join("oxilean-infoview-golden");
        let saved = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(dir.join(name), actual.join("\n") + "\n"));
        out.push(match saved {
            Ok(()) => format!("actual lines saved to {}", dir.join(name).display()),
            Err(e) => format!("actual lines not saved: {e}"),
        });
    }
    out
}

fn actual_messages() -> Vec<String> {
    example_messages().iter().map(|(_, f)| f()).collect()
}

#[test]
fn golden_messages() {
    if crate::data_gate::absent() {
        return;
    }
    let diff = compare_golden("messages.jsonl", &actual_messages());
    assert!(diff.is_empty(), "[golden-messages]\n{}", diff.join("\n"));
}

#[test]
fn golden_snapshots() {
    if crate::data_gate::absent() {
        return;
    }
    let actual: Vec<String> = snapshot_lines().into_iter().map(|(_, l)| l).collect();
    let diff = compare_golden("snapshots.jsonl", &actual);
    assert!(diff.is_empty(), "[golden-snapshots]\n{}", diff.join("\n"));
}

/// `golden-flow`: the flow-slot examples equal `flow.jsonl`, each round-trips through its type,
/// every slot state of this version has an example, and `PROTOCOL.md` shows each line.
#[test]
fn golden_flow() {
    if crate::data_gate::absent() {
        return;
    }
    let actual = flow_lines();
    let diff = compare_golden("flow.jsonl", &actual);
    assert!(diff.is_empty(), "[golden-flow]\n{}", diff.join("\n"));
    let doc =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("PROTOCOL.md"))
            .unwrap_or_default();
    let mut states = std::collections::BTreeSet::new();
    for l in &actual {
        assert!(
            doc.contains(l.as_str()),
            "[golden-flow] PROTOCOL.md lacks {l}"
        );
        let v: Value = serde_json::from_str(l).unwrap_or_default();
        let back = if let Some(d) = v.get("data_flow") {
            let slot: DataFlowSlot =
                serde_json::from_value(d.clone()).unwrap_or(DataFlowSlot::Unknown);
            states.insert(format!("data {}", slot_key(d)));
            serde_json::to_value(&slot).unwrap_or_default() == *d
        } else if let Some(e) = v.get("effect_flow") {
            let slot: EffectFlowSlot =
                serde_json::from_value(e.clone()).unwrap_or(EffectFlowSlot::Unknown);
            states.insert(format!("effect {}", slot_key(e)));
            serde_json::to_value(&slot).unwrap_or_default() == *e
        } else if let Some(s) = v.get("signature") {
            let sig: Signature =
                serde_json::from_value(s.clone()).unwrap_or_else(|e| panic!("{e}"));
            states.insert(format!("signature {}", s["elaborated"]["state"]));
            serde_json::to_value(&sig).unwrap_or_default() == *s
        } else {
            false
        };
        assert!(back, "[golden-flow] does not round-trip: {l}");
    }
    let want = [
        "data not_applicable/no_term_under_cursor",
        "data not_applicable/tactic_proof",
        "data present/declaration_body",
        "data present/tactic_term",
        "data unsupported/command_not_parsed",
        "data unsupported/not_reached_by_elaborator",
        "effect not_applicable/no_do_block",
        "effect unsupported/command_not_parsed",
        "effect unsupported/do_not_elaborated",
        "signature \"elaborated\"",
        "signature \"not_elaborated\"",
    ];
    let got: Vec<&str> = states.iter().map(String::as_str).collect();
    assert_eq!(got, want, "[golden-flow] slot states with an example");
}

#[test]
fn golden_flow_mismatch_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    // Planted fault: one field of the first flow example changed.
    let mut actual = flow_lines();
    if let Some(first) = actual.first_mut() {
        *first = first.replacen("\"is_complete\":true", "\"is_complete\":false", 1);
    }
    assert!(
        !compare_golden("flow.jsonl", &actual).is_empty(),
        "golden-flow did not catch a changed field"
    );
}

/// `state/reason`, `state/cause` or `state/scope` of a slot value.
fn slot_key(v: &Value) -> String {
    let state = v["state"].as_str().unwrap_or_default();
    let detail = v["reason"]
        .as_str()
        .or_else(|| v["cause"].as_str())
        .or_else(|| v["dag"]["scope"]["scope"].as_str())
        .unwrap_or_default();
    format!("{state}/{detail}")
}

#[test]
fn golden_mismatch_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    // Planted fault: one field of the snapshot example changed.
    let mut actual = actual_messages();
    for l in actual.iter_mut() {
        if l.starts_with("{\"type\":\"snapshot\"") {
            *l = l.replacen("\"generation\":1", "\"generation\":2", 1);
        }
    }
    let diff = compare_golden("messages.jsonl", &actual);
    assert!(
        !diff.is_empty(),
        "golden-messages did not catch a changed field"
    );
}

#[test]
fn every_message_round_trips() {
    if crate::data_gate::absent() {
        return;
    }
    let lines = golden_lines("messages.jsonl")
        .into_iter()
        .chain(golden_lines("snapshots.jsonl"));
    for line in lines {
        let v: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("[round-trip] {e}"));
        let ty = v["type"].as_str().unwrap_or_default().to_string();
        let client = matches!(ty.as_str(), "ready" | "navigate" | "set_cursor");
        let again = if client {
            let m: ClientMessage =
                decode_line(&line).unwrap_or_else(|e| panic!("[round-trip] {ty}: {e}"));
            assert_eq!(m.type_name(), ty, "[round-trip]");
            let encoded = encode_line(&m).unwrap_or_else(|e| panic!("[round-trip] {e}"));
            let back: ClientMessage = decode_line(&encoded).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(back, m, "[round-trip] {ty}");
            encoded
        } else {
            let m: ServerMessage =
                decode_line(&line).unwrap_or_else(|e| panic!("[round-trip] {ty}: {e}"));
            assert_eq!(m.type_name(), ty, "[round-trip]");
            let encoded = encode_line(&m).unwrap_or_else(|e| panic!("[round-trip] {e}"));
            let back: ServerMessage = decode_line(&encoded).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(back, m, "[round-trip] {ty}");
            encoded
        };
        assert_eq!(
            again,
            format!("{line}\n"),
            "[round-trip] {ty}: re-encoded line differs"
        );
    }
}

#[test]
fn every_message_type_has_an_example() {
    let names: Vec<String> = example_messages().into_iter().map(|(n, _)| n).collect();
    for want in [
        "server:connected",
        "server:cursor",
        "server:snapshot",
        "server:diagnostics",
        "server:error",
        "server:file_focused",
        "server:file_closed",
        "client:ready",
        "client:navigate",
        "client:set_cursor",
    ] {
        assert!(
            names.iter().any(|n| n == want),
            "[coverage] no example of {want}"
        );
    }
}

/// Fields whose string values are enum values.
const ENUM_FIELDS: &[&str] = &[
    "type",
    "state",
    "reason",
    "status",
    "place",
    "kind",
    "change",
    "side",
    "severity",
    "stage",
    "binder",
    "mode",
    "source",
    "why",
    "transport",
];

fn snake(s: &str) -> bool {
    !s.is_empty()
        && s.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn check_casing(v: &Value, path: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            for (k, x) in map {
                if !snake(k) {
                    out.push(format!("{path}.{k}: key not snake_case"));
                }
                // `type` is the message type at the top level; deeper it is a printed type.
                let enum_field =
                    ENUM_FIELDS.contains(&k.as_str()) && (k != "type" || path.is_empty());
                if enum_field {
                    if let Value::String(s) = x {
                        if !snake(s) {
                            out.push(format!("{path}.{k} = {s:?}: value not snake_case"));
                        }
                    }
                }
                check_casing(x, &format!("{path}.{k}"), out);
            }
        }
        Value::Array(a) => {
            for x in a {
                check_casing(x, path, out);
            }
        }
        _ => {}
    }
}

#[test]
fn one_casing_everywhere() {
    if crate::data_gate::absent() {
        return;
    }
    let mut out = Vec::new();
    for line in golden_lines("messages.jsonl")
        .into_iter()
        .chain(golden_lines("snapshots.jsonl"))
    {
        let v: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}"));
        check_casing(&v, "", &mut out);
    }
    out.sort();
    out.dedup();
    assert!(out.is_empty(), "[casing]\n{}", out.join("\n"));
}

#[test]
fn protocol_md_shows_every_example() {
    if crate::data_gate::absent() {
        return;
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("PROTOCOL.md");
    let doc = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for line in golden_lines("messages.jsonl") {
        assert!(
            doc.contains(&line),
            "[protocol-md] PROTOCOL.md lacks the example line {}…",
            line.get(..80).unwrap_or(&line)
        );
    }
}

#[test]
fn decode_edge_cases() {
    // `ready` without fields.
    let m: ClientMessage =
        decode_line("{\"type\":\"ready\"}\r\n").unwrap_or_else(|e| panic!("[decode] {e}"));
    assert_eq!(
        m,
        ClientMessage::Ready {
            protocol_version: None,
            client: None,
            secret: None
        }
    );
    // A position without its byte offset.
    let m: ClientMessage = decode_line(
        "{\"type\":\"navigate\",\"uri\":\"file:///a.lean\",\"position\":{\"line\":1,\"character\":2}}",
    )
    .unwrap_or_else(|e| panic!("[decode] {e}"));
    match m {
        ClientMessage::Navigate { position, .. } => assert_eq!(position.byte, None),
        other => panic!("[decode] {other:?}"),
    }
    // An unknown type, a missing field, and not JSON are errors.
    assert!(
        decode_line::<ClientMessage>("{\"type\":\"jump\"}").is_err(),
        "[decode]"
    );
    assert!(
        decode_line::<ClientMessage>("{\"type\":\"set_cursor\",\"uri\":\"x\"}").is_err(),
        "[decode]"
    );
    assert!(
        decode_line::<ServerMessage>("connected").is_err(),
        "[decode]"
    );
    // A server message is not a client message.
    assert!(
        decode_line::<ClientMessage>("{\"type\":\"error\",\"message\":\"x\"}").is_err(),
        "[decode]"
    );
}
