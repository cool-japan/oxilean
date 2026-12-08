//! Between the language server's own JSON ([`JsonValue`], [`Position`]) and the infoview
//! protocol's serde types.

use crate::lsp::{JsonValue, Position};
use oxilean_infoview::protocol::Position as InfoPosition;
use serde::Serialize;

/// The language server's JSON value of a `serde_json` value.
pub fn from_serde(value: &serde_json::Value) -> JsonValue {
    match value {
        serde_json::Value::Null => JsonValue::Null,
        serde_json::Value::Bool(b) => JsonValue::Bool(*b),
        serde_json::Value::Number(n) => JsonValue::Number(n.as_f64().unwrap_or(0.0)),
        serde_json::Value::String(s) => JsonValue::String(s.clone()),
        serde_json::Value::Array(items) => JsonValue::Array(items.iter().map(from_serde).collect()),
        serde_json::Value::Object(map) => JsonValue::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), from_serde(v)))
                .collect(),
        ),
    }
}

/// The language server's JSON value of any serializable protocol value (`null` if it cannot be
/// serialized, which the protocol's plain data types never fail to do).
pub fn to_json<T: Serialize>(value: &T) -> JsonValue {
    serde_json::to_value(value)
        .map(|v| from_serde(&v))
        .unwrap_or(JsonValue::Null)
}

/// The protocol position of an LSP position (0-based line, UTF-16 column; no byte offset: the
/// snapshot computes it from the text).
pub fn info_position(pos: &Position) -> InfoPosition {
    InfoPosition::lsp(pos.line, pos.character)
}

/// The LSP position of a protocol position.
pub fn lsp_position(pos: &InfoPosition) -> Position {
    Position::new(pos.line, pos.character)
}

/// The `uri` of the `textDocument` of a request's parameters.
pub fn text_document_uri(params: &JsonValue) -> Option<&str> {
    params
        .get("textDocument")
        .and_then(|td| td.get("uri"))
        .and_then(|v| v.as_str())
}

/// The `position` of a request's parameters.
pub fn param_position(params: &JsonValue) -> Option<Position> {
    params
        .get("position")
        .and_then(|p| Position::from_json(p).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_values_convert_with_their_order_and_text() {
        let v = serde_json::json!({"b": [1, 2.5, null], "a": {"s": "⊢ p ∧ q"}, "t": true});
        let j = from_serde(&v);
        assert_eq!(
            j.get("a").and_then(|a| a.get("s")).and_then(|s| s.as_str()),
            Some("⊢ p ∧ q")
        );
        let b = j
            .get("b")
            .and_then(|b| b.as_array())
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            b,
            vec![
                JsonValue::Number(1.0),
                JsonValue::Number(2.5),
                JsonValue::Null
            ]
        );
        assert_eq!(j.get("t"), Some(&JsonValue::Bool(true)));
    }

    #[test]
    fn positions_convert_both_ways() {
        let p = Position::new(3, 7);
        let i = info_position(&p);
        assert_eq!((i.line, i.character, i.byte), (3, 7, None));
        assert_eq!(lsp_position(&i), p);
    }
}
