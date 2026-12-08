//! The compatibility rule of the protocol, applied when a line is decoded.
//!
//! A receiver of this version keeps working with a later peer for everything it knows, names
//! once what it does not know, never shows something wrong, and never ends a connection because
//! of it:
//!
//! - an **unknown message type** is ignored ([`Decoded::UnknownType`]); a client names it, a
//!   server answers with an `error` that names it and keeps the connection;
//! - an **unknown field** is ignored ([`Unknown::Field`]);
//! - an **unknown value of an enumeration** (a status, a node kind, a slot state, …) decodes as
//!   the enumeration's `unknown` variant ([`Unknown::Value`] names the value); the receiver
//!   shows "unknown" there, never a guess;
//! - a **known type that does not decode** (a missing field, a wrong type) is malformed
//!   ([`Decoded::Malformed`]), as before.
//!
//! How the unknown parts are found: the line is decoded twice, once as a JSON value and once as
//! the typed message; the typed message is encoded again and compared with the value. A field of
//! the value that the typed message does not have is an unknown field; a string that came back
//! as `"unknown"` is an unknown enumeration value. (`null`, `[]` and `{}` fields are not
//! compared: an absent optional field and an empty one mean the same, and fields added after
//! version 1 are encoded only when not empty.)

use super::messages::{ClientMessage, DecodeError, ServerMessage};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::fmt;

/// The `type` values of the server messages this version knows.
pub const SERVER_TYPES: &[&str] = &[
    "connected",
    "cursor",
    "snapshot",
    "diagnostics",
    "error",
    "file_focused",
    "file_closed",
];

/// The `type` values of the client messages this version knows.
pub const CLIENT_TYPES: &[&str] = &["ready", "navigate", "set_cursor"];

/// The tag fields of the internally tagged enumerations whose variants carry fields
/// (`status`, `state`, `reason`, `place`, `transport`, `scope`, `outcome`).
const TAG_KEYS: &[&str] = &[
    "status",
    "state",
    "reason",
    "place",
    "transport",
    "scope",
    "outcome",
];

/// The string an unknown enumeration value is encoded as (the `unknown` variants).
pub const UNKNOWN_VALUE: &str = "unknown";

/// A message enumeration with a `type` tag: the types this version knows.
pub trait Tagged: Serialize + DeserializeOwned {
    /// The known `type` values.
    const TYPES: &'static [&'static str];
}

impl Tagged for ServerMessage {
    const TYPES: &'static [&'static str] = SERVER_TYPES;
}

impl Tagged for ClientMessage {
    const TYPES: &'static [&'static str] = CLIENT_TYPES;
}

/// Something in a line that this version does not know.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Unknown {
    /// A message type (the line was ignored).
    MessageType(String),
    /// A field, by its path (`snapshot.block.new_field`; `[]` stands for any array element).
    Field(String),
    /// A value of an enumeration, by its path and the value (`snapshot.block.status`, `x`).
    Value {
        /// Where the value is.
        path: String,
        /// The value.
        value: String,
    },
}

impl Unknown {
    /// The text a receiver shows once, after "newer peer: ".
    pub fn describe(&self) -> String {
        match self {
            Unknown::MessageType(t) => format!("message `{t}` ignored"),
            Unknown::Field(p) => format!("field `{p}` ignored"),
            Unknown::Value { path, value } => format!("`{path}` value `{value}` shown as unknown"),
        }
    }
}

impl fmt::Display for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.describe())
    }
}

/// A line decoded by the compatibility rule.
#[derive(Debug)]
#[non_exhaustive]
pub enum Decoded<T> {
    /// A message of a known type, with what in it this version does not know.
    Message {
        /// The message.
        message: T,
        /// Unknown fields and enumeration values in it (empty for a line of this version).
        unknown: Vec<Unknown>,
    },
    /// A message of a type this version does not know: ignored.
    UnknownType(String),
    /// Not a message: not JSON, no `type`, or a known type that does not decode.
    Malformed(DecodeError),
}

#[cfg(any(test, feature = "planted-faults"))]
pub use crate::faults::DecodeFault;

fn strip(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r'])
}

/// Decodes one line by the compatibility rule (see the module documentation).
pub fn decode_by_rule<T: Tagged>(line: &str) -> Decoded<T> {
    decode_rule(line, false)
}

/// [`decode_by_rule`] with a planted fault (feature `planted-faults`).
#[cfg(any(test, feature = "planted-faults"))]
pub fn decode_by_rule_with<T: Tagged>(line: &str, fault: Option<DecodeFault>) -> Decoded<T> {
    decode_rule(line, fault == Some(DecodeFault::UnknownTypeFatal))
}

/// [`decode_by_rule`]; with `unknown_type_fatal` (the planted fault
/// `DecodeFault::UnknownTypeFatal`), a message of an unknown type is malformed.
pub(crate) fn decode_rule<T: Tagged>(line: &str, unknown_type_fatal: bool) -> Decoded<T> {
    let value: Value = match serde_json::from_str(strip(line)) {
        Ok(v) => v,
        Err(error) => return Decoded::Malformed(DecodeError { error }),
    };
    let ty = value
        .get("type")
        .and_then(Value::as_str)
        .map(str::to_string);
    if let Some(t) = &ty {
        if !T::TYPES.contains(&t.as_str()) && !unknown_type_fatal {
            return Decoded::UnknownType(t.clone());
        }
    }
    let message: T = match serde_json::from_value(value.clone()) {
        Ok(m) => m,
        Err(error) => return Decoded::Malformed(DecodeError { error }),
    };
    let mut unknown = Vec::new();
    if let Ok(again) = serde_json::to_value(&message) {
        let mut path = ty.unwrap_or_default();
        compare(&value, &again, &mut path, &mut unknown);
    }
    unknown.sort();
    unknown.dedup();
    Decoded::Message { message, unknown }
}

/// Decodes a server line by the rule.
pub fn decode_server_line(line: &str) -> Decoded<ServerMessage> {
    decode_by_rule(line)
}

/// Decodes a client line by the rule.
pub fn decode_client_line(line: &str) -> Decoded<ClientMessage> {
    decode_by_rule(line)
}

fn push(path: &mut String, key: &str) -> usize {
    let len = path.len();
    if !path.is_empty() {
        path.push('.');
    }
    path.push_str(key);
    len
}

/// `null`, `[]` or `{}`: an absent optional field means the same, and a field encoded only when
/// not empty (`skip_serializing_if`) comes back absent; such a value carries nothing unknown.
fn is_empty_value(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

fn is_unknown_of(original: &Value, again: Option<&Value>) -> Option<String> {
    match (original, again) {
        (Value::String(s), Some(Value::String(u))) if u == UNKNOWN_VALUE && s != UNKNOWN_VALUE => {
            Some(s.clone())
        }
        _ => None,
    }
}

/// Compares the received `original` with the typed message encoded `again` (see the module
/// documentation).
fn compare(original: &Value, again: &Value, path: &mut String, out: &mut Vec<Unknown>) {
    match (original, again) {
        (Value::Object(o), Value::Object(a)) => {
            // The tag of an internally tagged enumeration that came back as `unknown`: the
            // fields of that variant are not known either, and are not named one by one.
            let mut unknown_variant = false;
            for (k, v) in o {
                if k == "type" {
                    continue;
                }
                if let Some(value) = is_unknown_of(v, a.get(k)) {
                    let len = push(path, k);
                    out.push(Unknown::Value {
                        path: path.clone(),
                        value,
                    });
                    path.truncate(len);
                    unknown_variant |= TAG_KEYS.contains(&k.as_str());
                }
            }
            for (k, v) in o {
                if is_empty_value(v) || k == "type" {
                    continue;
                }
                let len = push(path, k);
                match a.get(k) {
                    None if !unknown_variant => out.push(Unknown::Field(path.clone())),
                    None => {}
                    // An unknown value was named above.
                    Some(av) if is_unknown_of(v, Some(av)).is_some() => {}
                    Some(av) => compare(v, av, path, out),
                }
                path.truncate(len);
            }
        }
        (Value::Array(o), Value::Array(a)) => {
            let len = path.len();
            path.push_str("[]");
            for (ov, av) in o.iter().zip(a.iter()) {
                if let Some(value) = is_unknown_of(ov, Some(av)) {
                    out.push(Unknown::Value {
                        path: path.clone(),
                        value,
                    });
                } else {
                    compare(ov, av, path, out);
                }
            }
            path.truncate(len);
        }
        _ => {
            if let Some(value) = is_unknown_of(original, Some(again)) {
                out.push(Unknown::Value {
                    path: path.clone(),
                    value,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{DeclStatus, NodeKind, Side, StepErrorKind};

    #[test]
    fn serde_other_catches_plain_and_tagged_enums() {
        let k: NodeKind = serde_json::from_str("\"lambda_box\"").expect("unknown kind decodes");
        assert_eq!(k, NodeKind::Unknown);
        let s: Side = serde_json::from_str("\"middle\"").expect("unknown side decodes");
        assert_eq!(s, Side::Unknown);
        let st: DeclStatus =
            serde_json::from_str("{\"status\":\"refuted\",\"why\":1}").expect("tagged decodes");
        assert_eq!(st, DeclStatus::Unknown);
        let e: crate::protocol::StepError = serde_json::from_str(
            "{\"kind\":\"timeout\",\"after_ms\":5,\"message\":\"m\",\"reported\":true}",
        )
        .expect("flattened tagged decodes");
        assert_eq!(e.kind, StepErrorKind::Unknown);
        assert_eq!(e.message, "m");
    }

    #[test]
    fn unknown_type_field_and_value_are_named() {
        match decode_server_line("{\"type\":\"progress\",\"percent\":3}") {
            Decoded::UnknownType(t) => assert_eq!(t, "progress"),
            other => panic!("{other:?}"),
        }
        let line = "{\"type\":\"cursor\",\"uri\":\"file:///a.lean\",\"position\":{\"line\":1,\"character\":2,\"byte\":3},\"source\":\"telepathy\",\"color\":\"red\"}";
        match decode_server_line(line) {
            Decoded::Message { message, unknown } => {
                assert_eq!(message.type_name(), "cursor");
                assert_eq!(
                    unknown,
                    vec![
                        Unknown::Field("cursor.color".to_string()),
                        Unknown::Value {
                            path: "cursor.source".to_string(),
                            value: "telepathy".to_string()
                        },
                    ]
                );
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            decode_server_line("{\"type\":\"cursor\"}"),
            Decoded::Malformed(_)
        ));
        assert!(matches!(
            decode_server_line("not json"),
            Decoded::Malformed(_)
        ));
        assert!(matches!(
            decode_by_rule_with::<ServerMessage>(
                "{\"type\":\"progress\"}",
                Some(DecodeFault::UnknownTypeFatal)
            ),
            Decoded::Malformed(_)
        ));
    }

    /// Severity `information` (round 3, D5): this version reads it with nothing unknown; a
    /// peer that does not know a severity (an older one meets `information`, this one meets
    /// `hint`) reads it as `unknown` and names the value, and the message still decodes.
    #[test]
    fn the_severity_information_and_an_unknown_severity() {
        let item = |severity: &str| {
            format!(
                "{{\"type\":\"diagnostics\",\"uri\":\"file:///a.lean\",\"generation\":1,\"items\":[{{\"severity\":\"{severity}\",\"stage\":\"elaboration\",\"message\":\"two : Nat\",\"range\":{{\"start\":{{\"line\":4,\"character\":0,\"byte\":40}},\"end\":{{\"line\":4,\"character\":6,\"byte\":46}}}},\"decl\":2,\"precise\":true}}]}}"
            )
        };
        let s: crate::protocol::Severity =
            serde_json::from_str("\"information\"").expect("information decodes");
        assert_eq!(s, crate::protocol::Severity::Information);
        assert_eq!(
            serde_json::to_string(&crate::protocol::Severity::Information).ok(),
            Some("\"information\"".to_string())
        );
        match decode_server_line(&item("information")) {
            Decoded::Message { message, unknown } => {
                assert_eq!(message.type_name(), "diagnostics");
                assert!(unknown.is_empty(), "{unknown:?}");
            }
            other => panic!("{other:?}"),
        }
        match decode_server_line(&item("hint")) {
            Decoded::Message { message, unknown } => {
                assert_eq!(message.type_name(), "diagnostics");
                assert_eq!(
                    unknown,
                    vec![Unknown::Value {
                        path: "diagnostics.items[].severity".to_string(),
                        value: "hint".to_string()
                    }]
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_line_of_this_version_has_nothing_unknown() {
        let line = "{\"type\":\"ready\"}";
        match decode_client_line(line) {
            Decoded::Message { unknown, .. } => assert!(unknown.is_empty()),
            other => panic!("{other:?}"),
        }
        // Known fields that are present but empty (encoded only when not empty) are not
        // unknown fields.
        let line = "{\"type\":\"connected\",\"protocol_version\":1,\"server\":{\"name\":\"s\",\"version\":\"1\"},\"file_uri\":null,\"editor\":null,\"mode\":\"lsp\",\"instance\":null,\"workspace_folders\":[]}";
        match decode_server_line(line) {
            Decoded::Message { unknown, .. } => assert!(unknown.is_empty(), "{unknown:?}"),
            other => panic!("{other:?}"),
        }
    }
}
