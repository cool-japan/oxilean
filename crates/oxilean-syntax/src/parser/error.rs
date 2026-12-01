//! The error value of the parser (`Lean.Parser.Error`, `Lean/Parser/Types.lean`).

use crate::syntax::Syntax;
use std::fmt;

/// `Lean.Parser.Error`: why a parser failed.
///
/// A parser state holds at most one error. When alternatives fail at the same position their
/// errors are **merged** ([`ParserError::merge`]); which alternatives are merged, and in which
/// order, is part of the engine's behaviour (`orelse`, longest match), and the order is visible
/// in the result because merging is not symmetric.
#[derive(Clone, Debug, Default)]
pub struct ParserError {
    /// `unexpectedTk`: the token the error is about, or `missing`. When it is not `missing` the
    /// message ("unexpected token '…'", "unexpected identifier") and its range are computed from
    /// it when the error is reported; otherwise the error is reported at the position of the
    /// state.
    pub unexpected_tk: Syntax,
    /// `unexpected`: an explicit description of what was found (`""` if none), such as
    /// `unexpected end of input`.
    pub unexpected: String,
    /// `expected`: descriptions of what would have been accepted, in the order they were
    /// collected (sorted and deduplicated only when printed).
    pub expected: Vec<String>,
}

impl ParserError {
    /// An error with one expected item (`{ expected := [msg] }`, as `ParserState.mkError`).
    pub fn expected(msg: &str) -> ParserError {
        ParserError {
            expected: vec![msg.to_owned()],
            ..ParserError::default()
        }
    }

    /// `Error.merge e₁ e₂` with `self = e₁`, `other = e₂`: the **merge rule**.
    ///
    /// * `unexpectedTk` is that of the **second** error, unconditionally;
    /// * `unexpected` is that of the second error unless it is empty, then that of the first;
    /// * `expected` is the first list followed by the second.
    pub fn merge(&self, other: &ParserError) -> ParserError {
        ParserError {
            unexpected_tk: other.unexpected_tk.clone(),
            unexpected: if other.unexpected.is_empty() {
                self.unexpected.clone()
            } else {
                other.unexpected.clone()
            },
            expected: self
                .expected
                .iter()
                .chain(&other.expected)
                .cloned()
                .collect(),
        }
    }
}

impl PartialEq for ParserError {
    /// Lean's derived `BEq Error`: all three fields, the token compared with Lean's `==` on
    /// syntax, that is **without source information** ([`Syntax::struct_eq`]).
    /// `ParserState.mergeErrors` uses this to keep an error instead of merging it with itself.
    fn eq(&self, other: &ParserError) -> bool {
        self.unexpected_tk.struct_eq(&other.unexpected_tk)
            && self.unexpected == other.unexpected
            && self.expected == other.expected
    }
}

impl fmt::Display for ParserError {
    /// `Error.toString`: the `unexpected` text if there is one, then `expected a, b or c` with
    /// the expected items sorted (by code points) and adjacent duplicates removed; the two parts
    /// joined by `; `. Two items are joined by ` or `, more by `, ` with the last two joined by
    /// ` or `.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if !self.unexpected.is_empty() {
            parts.push(self.unexpected.clone());
        }
        if !self.expected.is_empty() {
            let mut expected = self.expected.clone();
            expected.sort();
            expected.dedup();
            let text = match expected.as_slice() {
                [] => String::new(),
                [one] => one.clone(),
                [init @ .., before_last, last] => {
                    let mut text = String::new();
                    for item in init {
                        text.push_str(item);
                        text.push_str(", ");
                    }
                    text.push_str(before_last);
                    text.push_str(" or ");
                    text.push_str(last);
                    text
                }
            };
            parts.push(format!("expected {text}"));
        }
        f.write_str(&parts.join("; "))
    }
}
