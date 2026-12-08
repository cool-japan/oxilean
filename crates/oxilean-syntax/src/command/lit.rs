//! The string and character helpers the syntax commands use (making string literals,
//! trimming, capitalising, checking atoms), ported from the Lean v4.37.0-rc1 sources named on
//! each function. The **decoders** of literal values (`decodeStrLit`, `decodeNatLitVal?`, …) are
//! [`crate::syntax::lit`], the one port of them in the crate (W9 instrument 2, K3); `String.quote`
//! is [`crate::format::string_quote`] (one port since the merge of the two W9 tracks).

use crate::format::string_quote;
use crate::name::{is_id_begin_escape, is_id_first};
use crate::syntax::{kinds, Syntax};
use crate::token::classes::is_whitespace;

/// `String.trimAscii` and `String.trimAsciiEnd`: re-exported from [`crate::token::classes`]
/// (their one port in the crate).
pub use crate::token::classes::{trim_ascii, trim_ascii_end};

/// `String.capitalize` (`Init/Data/String/Modify.lean`): the first character through
/// `Char.toUpper`, which changes ASCII lower-case letters only.
pub fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => {
            let mut out = String::with_capacity(s.len());
            out.push(c.to_ascii_uppercase());
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

/// `Syntax.mkStrLit s` (`Init/Meta/Defs.lean`, line 895): the `str` literal node of `s`, whose
/// atom is `String.quote s` ([`string_quote`], the one port of it in the crate).
pub fn mk_str_lit(s: &str) -> Syntax {
    Syntax::mk_node(
        kinds::str_lit().clone(),
        vec![Syntax::mk_atom(&string_quote(s))],
    )
}

/// `isValidAtom` of `Lean.Elab.Term.toParserDescr` (`Lean/Elab/Syntax.lean`, lines 251-260).
pub fn is_valid_atom(s: &str) -> bool {
    let s = trim_ascii(s);
    let mut chars = s.chars();
    let Some(front) = chars.next() else {
        return false;
    };
    let second = chars.next();
    (front != '\'' || s.starts_with("''"))
        && front != '"'
        && !is_id_begin_escape(front)
        && !(front == '`'
            && (s.len() == 1 || second.is_some_and(|c| is_id_first(c) || is_id_begin_escape(c))))
        && !front.is_ascii_digit()
        && !s.chars().any(is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atoms_are_validated_as_lean_does() {
        assert!(is_valid_atom(" + "));
        assert!(is_valid_atom("''"));
        assert!(is_valid_atom("`("));
        assert!(!is_valid_atom("'a"));
        assert!(!is_valid_atom("`a"));
        assert!(!is_valid_atom("`"));
        assert!(!is_valid_atom("1x"));
        assert!(!is_valid_atom("a b"));
        assert!(!is_valid_atom("  "));
        assert!(!is_valid_atom("«x"));
    }

    #[test]
    fn capitalize_and_trim() {
        assert_eq!(capitalize("abc"), "Abc");
        assert_eq!(capitalize("éa"), "éa");
        assert_eq!(trim_ascii(" \tx \n"), "x");
        assert_eq!(trim_ascii("\u{a0}x"), "\u{a0}x");
    }
}
