//! The token table of real Lean and how OxiLean's lexer reads each of its tokens.
//!
//! `lean_core_tokens.tsv` holds every token of Lean v4.37.0-rc1's table (`import Lean, Lake`,
//! all syntax categories, as Lean's own tokenizer uses it: one table for terms, tactics and
//! commands), copied from the grammar dump in `oxilean-syntax`, with two columns of OxiLean's:
//! how its lexer reads the token written alone, and what OxiLean does with it. The tests pin
//! both against the lexer and the parser.
//!
//! Lean's tokenizer reads the longest token of its table at a position (`tokenFn`,
//! `matchPrefix` of the token trie); an identifier wins when it is longer. Where OxiLean's lexer
//! has no token, or a shorter one, OxiLean does not read Lean's token: the lexer's error and the
//! parser's errors then name it ([`unread_token_message`]).

use std::collections::HashMap;
use std::sync::OnceLock;

/// The table (see the module documentation).
const LEAN_CORE_TOKENS: &str = include_str!("lean_core_tokens.tsv");

/// One row of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeanToken {
    /// The token's text.
    pub text: String,
    /// How OxiLean's lexer reads it written alone (`token`, `word`, `split: …`, `unknown`,
    /// `comment`).
    pub lexing: String,
    /// What OxiLean does with it (`read …` or `not read: …`).
    pub treatment: String,
}

impl LeanToken {
    /// Whether OxiLean's parser reads this token (the treatment starts with `read`).
    pub fn is_read(&self) -> bool {
        self.treatment.starts_with("read")
    }
}

/// Every row of the table, in its order.
pub fn lean_core_tokens() -> &'static [LeanToken] {
    static ROWS: OnceLock<Vec<LeanToken>> = OnceLock::new();
    ROWS.get_or_init(|| {
        LEAN_CORE_TOKENS
            .lines()
            .filter(|l| !l.starts_with("# ") && !l.is_empty())
            .filter_map(|l| {
                let mut cols = l.splitn(3, '\t');
                let text = cols.next()?.to_string();
                let lexing = cols.next().unwrap_or_default().to_string();
                let treatment = cols.next().unwrap_or_default().to_string();
                Some(LeanToken {
                    text,
                    lexing,
                    treatment,
                })
            })
            .collect()
    })
}

/// The rows by text.
fn by_text() -> &'static HashMap<&'static str, &'static LeanToken> {
    static MAP: OnceLock<HashMap<&'static str, &'static LeanToken>> = OnceLock::new();
    MAP.get_or_init(|| {
        lean_core_tokens()
            .iter()
            .map(|t| (t.text.as_str(), t))
            .collect()
    })
}

/// The row of the token `text`.
pub fn lean_token(text: &str) -> Option<&'static LeanToken> {
    by_text().get(text).copied()
}

/// The longest token of Lean's table that `text` starts with.
pub fn longest_lean_token(text: &str) -> Option<&'static LeanToken> {
    lean_core_tokens()
        .iter()
        .filter(|t| text.starts_with(t.text.as_str()))
        .max_by_key(|t| t.text.len())
}

/// The message of an error at a token of Lean's table that OxiLean's parser does not read.
pub fn unread_token_message(text: &str) -> String {
    format!("{UNREAD_PREFIX}{text}{UNREAD_SUFFIX}")
}

const UNREAD_PREFIX: &str = "OxiLean's parser does not read the token `";
const UNREAD_SUFFIX: &str = "` yet";

/// The token named by a message of [`unread_token_message`].
pub fn unread_token_in(message: &str) -> Option<&str> {
    message
        .strip_prefix(UNREAD_PREFIX)
        .and_then(|rest| rest.strip_suffix(UNREAD_SUFFIX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::tokens::TokenKind;

    /// How the lexer reads `text` written alone (the `lexing` column).
    fn lexing(text: &str) -> String {
        if text == "/--" || text == "/-!" {
            return "comment".to_string();
        }
        let tokens: Vec<_> = Lexer::new(text)
            .tokenize()
            .into_iter()
            .filter(|t| t.kind != TokenKind::Eof)
            .collect();
        if tokens.iter().any(|t| matches!(t.kind, TokenKind::Error(_))) {
            return "unknown".to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let piece = |t: &crate::tokens::Token| -> String {
            chars[t.span.start.min(chars.len())..t.span.end.min(chars.len())]
                .iter()
                .collect()
        };
        match tokens.as_slice() {
            [one] if one.span.start == 0 && one.span.end == chars.len() => match one.kind {
                TokenKind::Symbol(_) => "token".to_string(),
                TokenKind::Ident(_) => "word".to_string(),
                _ if text
                    .chars()
                    .next()
                    .is_some_and(crate::lexer::read::is_id_first) =>
                {
                    "word".to_string()
                }
                _ => "token".to_string(),
            },
            many => format!(
                "split: {}",
                many.iter().map(piece).collect::<Vec<_>>().join(" ")
            ),
        }
    }

    /// The `lexing` column is what the lexer does: a change of the lexer that reads a token
    /// differently must update the table (and its treatment).
    #[test]
    fn the_lexing_column_is_the_lexer() {
        let mut wrong = Vec::new();
        for row in lean_core_tokens() {
            let actual = lexing(&row.text);
            if actual != row.lexing {
                wrong.push(format!("{}\t{}\t(table: {})", row.text, actual, row.lexing));
            }
        }
        if !wrong.is_empty() {
            let path = std::env::temp_dir().join("oxilean_lean_core_tokens.actual.tsv");
            let all: Vec<String> = lean_core_tokens()
                .iter()
                .map(|r| format!("{}\t{}\t{}", r.text, lexing(&r.text), r.treatment))
                .collect();
            let _ = std::fs::write(&path, all.join("\n"));
            panic!(
                "{} rows differ (all rows as lexed now: {}):\n{}",
                wrong.len(),
                path.display(),
                wrong.join("\n")
            );
        }
    }

    /// Every row has a treatment; a token the lexer does not read whole is either read by the
    /// parser from its parts (the treatment says where) or named as not read.
    #[test]
    fn every_token_has_a_treatment() {
        for row in lean_core_tokens() {
            assert!(
                row.treatment.starts_with("read") || row.treatment.starts_with("not read: "),
                "{row:?}"
            );
            if row.lexing == "unknown" {
                assert!(!row.treatment.starts_with("read whole"), "{row:?}");
            }
        }
    }
}
