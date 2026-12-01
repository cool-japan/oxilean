//! Unit tests of the token module: the character classes, the trie, a few direct calls, and the
//! planted faults (task 1.3, gate 3): each wrong implementation of [`super::faults::Fault`] must
//! make the real-Lean oracle (`tests/fixtures/token_fixture.out`) report differences.

use super::classes::*;
use super::faults::{with_fault, Fault};
use super::*;
use crate::parser::{
    run_parser_fn, InputContext, ParserContext, ParserFn, ParserModuleContext, ParserState,
};
use crate::syntax::{kinds, BytePos, SourceInfo, Span, Syntax};
use std::sync::Arc;

#[allow(dead_code)]
#[path = "../../tests/token/cases.rs"]
mod cases;
#[path = "../../tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "../../tests/token/replay.rs"]
mod replay;

use crate as ox;

// ----------------------------------------------------------------------------------------------
// Character classes

#[test]
fn whitespace_is_lean_whitespace_only() {
    for c in [' ', '\t', '\r', '\n'] {
        assert!(is_whitespace(c), "{c:?}");
    }
    // Whitespace for Rust, not for Lean.
    for c in [
        '\u{b}', '\u{c}', '\u{85}', '\u{a0}', '\u{2003}', '\u{2028}', '\u{3000}',
    ] {
        assert!(c.is_whitespace() && !is_whitespace(c), "{c:?}");
    }
    assert!(!is_whitespace('a') && !is_whitespace('\u{feff}'));
}

#[test]
fn digits_letters_and_quotables_are_ascii() {
    assert!(('0'..='9').all(is_digit));
    assert!(!is_digit('٣') && !is_digit('₁') && !is_digit('a'));
    assert!(is_alpha('a') && is_alpha('Z') && !is_alpha('α') && !is_alpha('_'));
    for c in "0123456789abcdefABCDEF".chars() {
        assert!(is_hex_digit(c), "{c:?}");
    }
    assert!(!is_hex_digit('g') && !is_hex_digit('G') && !is_hex_digit('ａ'));
    for c in ['\\', '"', '\'', 'r', 'n', 't'] {
        assert!(is_quotable_char_default(c), "{c:?}");
    }
    for c in ['0', 'x', 'u', 'a', '\n', 'b', 'f', 'v'] {
        assert!(!is_quotable_char_default(c), "{c:?}");
    }
    assert!(is_id_first_or_begin_escape('«') && is_id_first_or_begin_escape('α'));
    assert!(!is_id_first_or_begin_escape('»') && !is_id_first_or_begin_escape('1'));
    assert!(!is_id_first_or_begin_escape('λ'));
}

// ----------------------------------------------------------------------------------------------
// The trie

#[test]
fn trie_longest_match_over_shared_prefixes() {
    let table: TokenTable = [
        "+", "++", "+++", "+-", "-", "->", "-->", "→", "→ₗ", "→ₗ[", "a",
    ]
    .into_iter()
    .collect();
    let longest = |input: &str, at: usize| {
        table
            .match_prefix(input, BytePos::new(at), BytePos::new(input.len()))
            .map(|t| t.to_string())
    };
    assert_eq!(longest("++++", 0).as_deref(), Some("+++"));
    assert_eq!(longest("+++", 1).as_deref(), Some("++"));
    assert_eq!(longest("+-+", 0).as_deref(), Some("+-"));
    assert_eq!(longest("--", 0).as_deref(), Some("-"));
    assert_eq!(longest("-->", 0).as_deref(), Some("-->"));
    assert_eq!(longest("->x", 0).as_deref(), Some("->"));
    // A longer path without a token at its end falls back to the last token on the way.
    assert_eq!(longest("→ₗ[R]", 0).as_deref(), Some("→ₗ["));
    assert_eq!(longest("→ₗR", 0).as_deref(), Some("→ₗ"));
    assert_eq!(longest("→x", 0).as_deref(), Some("→"));
    // The bytes of a multi-byte character are matched one by one: a different last byte is
    // no match.
    assert_eq!(longest("↑", 0), None);
    assert_eq!(longest("b", 0), None);
    // Positions inside a character match nothing (no token starts with a continuation byte).
    assert_eq!(longest("→", 1), None);
}

#[test]
fn trie_end_bounds_the_match_and_empty_token_is_stored() {
    let mut table: TokenTable = ["ab", "abcd"].into_iter().collect();
    let at = |input: &str, end: usize| {
        table
            .match_prefix(input, BytePos::ZERO, BytePos::new(end))
            .map(|t| t.to_string())
    };
    assert_eq!(at("abcd", 4).as_deref(), Some("abcd"));
    assert_eq!(at("abcd", 3).as_deref(), Some("ab"));
    assert_eq!(at("abcd", 1), None);
    assert!(table.insert(""));
    assert_eq!(
        table
            .match_prefix("x", BytePos::ZERO, BytePos::new(1))
            .map(|t| t.to_string())
            .as_deref(),
        Some("")
    );
    assert_eq!(table.find_prefix("").len(), 3);
}

#[test]
fn trie_from_many_tokens_finds_each() {
    let tokens: Vec<String> = (0..500).map(|i| format!("t{i}x")).collect();
    let table: TokenTable = tokens.iter().map(String::as_str).collect();
    assert_eq!(table.len(), 500);
    for token in &tokens {
        let input = format!("{token}!");
        let found = table.match_prefix(&input, BytePos::ZERO, BytePos::new(input.len()));
        assert_eq!(found.map(|t| &**t), Some(token.as_str()));
    }
    assert_eq!(table.values().len(), 500);
}

// ----------------------------------------------------------------------------------------------
// Direct calls

fn run(p: ParserFn, input: &str, tokens: &[&str], s: &mut ParserState) {
    let table: TokenTable = tokens.iter().copied().collect();
    let env: crate::parser::EnvRef = Arc::new(replay_env::TableEnv(table.clone()));
    run_parser_fn(
        &p,
        InputContext::new(input, "<t>"),
        ParserModuleContext::new(env),
        table,
        s,
    );
}

mod replay_env {
    use crate::name::Name;
    use crate::parser::{
        AliasEntry, EnvRef, OpenDecl, Parser, ParserCategory, ParserConst, ParserConstError,
        ParserEnv, ParserResolution,
    };
    use crate::syntax::Syntax;
    use crate::token::TokenTable;

    pub(super) struct TableEnv(pub(super) TokenTable);

    impl ParserEnv for TableEnv {
        fn category(&self, _name: &Name) -> Option<&ParserCategory> {
            None
        }
        fn category_names(&self) -> Vec<Name> {
            Vec::new()
        }
        fn token_table(&self) -> TokenTable {
            self.0.clone()
        }
        fn is_syntax_node_kind(&self, _kind: &Name) -> bool {
            false
        }
        fn alias(&self, _alias: &Name) -> Option<&AliasEntry<Parser>> {
            None
        }
        fn contains_parser_const(&self, _decl_name: &Name) -> bool {
            false
        }
        fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
            Err(ParserConstError::Unknown(decl_name.clone()))
        }
        fn resolve_parser_name(
            &self,
            _ns: &Name,
            _open: &[OpenDecl],
            _ident: &Syntax,
        ) -> Vec<ParserResolution> {
            Vec::new()
        }
        fn is_namespace(&self, _ns: &Name) -> bool {
            false
        }
        fn activate_scoped(&self, _ns: &Name) -> Option<EnvRef> {
            None
        }
    }
}

fn token0() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| token_fn(&[], c, s))
}

#[test]
fn token_with_trailing_comment_and_cache_entry() {
    let input = "abc /- x -/ +";
    let mut s = ParserState::new(input, BytePos::ZERO);
    run(token0(), input, &["+"], &mut s);
    assert!(!s.has_error());
    let Some(Syntax::Ident(ident)) = s.stx_stack.back() else {
        panic!("an identifier is expected");
    };
    assert_eq!(&*ident.raw_val, "abc");
    assert_eq!(
        ident.info,
        SourceInfo::Original {
            leading: Span::empty_at(BytePos::ZERO),
            pos: BytePos::ZERO,
            trailing: Span::new(BytePos::new(3), BytePos::new(12)),
            end_pos: BytePos::new(3),
        }
    );
    assert_eq!(s.pos, BytePos::new(12));
    assert_eq!(s.cache.token_cache.start_pos, BytePos::ZERO);
    assert_eq!(s.cache.token_cache.stop_pos, BytePos::new(12));
}

#[test]
fn literal_nodes_hold_their_text() {
    let input = "0x1F 1.5e3 \"a\\nb\" 'c' `a.b r#\"q\"#";
    let mut s = ParserState::new(input, BytePos::ZERO);
    let expected = [
        (kinds::num_lit(), "0x1F"),
        (kinds::scientific_lit(), "1.5e3"),
        (kinds::str_lit(), "\"a\\nb\""),
        (kinds::char_lit(), "'c'"),
        (kinds::name_lit(), "`a.b"),
        (kinds::str_lit(), "r#\"q\"#"),
    ];
    for (kind, text) in expected {
        run(token0(), input, &[], &mut s);
        assert!(!s.has_error(), "{text}: {:?}", s.error_msg);
        assert_eq!(s.stx_stack.back().and_then(|t| t.is_lit(kind)), Some(text));
    }
    assert_eq!(s.pos, BytePos::new(input.len()));
}

#[test]
fn peek_leaves_the_position_and_fills_the_cache() {
    let input = "foo bar";
    let mut s = ParserState::new(input, BytePos::ZERO);
    let p: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        let first = peek_token(c, s);
        assert!(matches!(first, Ok(Syntax::Ident(_))));
        assert_eq!(s.pos, BytePos::ZERO);
        assert_eq!(s.stack_size(), 0);
        assert_eq!(s.cache.token_cache.stop_pos, BytePos::new(4));
    });
    run(p, input, &[], &mut s);
    // At the end of the input peekToken fails; the state is the failed one.
    let mut s = ParserState::new("", BytePos::ZERO);
    let p: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        let Err(e) = peek_token(c, s) else {
            panic!("an error is expected at the end of the input");
        };
        assert!(s.has_error());
        e.restore(s);
        assert!(!s.has_error() && s.stack_size() == 0);
    });
    run(p, "", &[], &mut s);
}

#[test]
fn deep_comments_and_long_literals_do_not_recurse() {
    let mut input = String::from("a ");
    for _ in 0..20_000 {
        input.push_str("/- ");
    }
    for _ in 0..20_000 {
        input.push_str("-/ ");
    }
    input.push('b');
    let mut s = ParserState::new(&input, BytePos::ZERO);
    run(token0(), &input, &[], &mut s);
    assert!(!s.has_error());
    assert_eq!(s.pos, BytePos::new(input.len() - 1));
    let long = format!("\"{}\"", "x".repeat(200_000));
    let mut s = ParserState::new(&long, BytePos::ZERO);
    run(token0(), &long, &[], &mut s);
    assert!(!s.has_error());
}

// ----------------------------------------------------------------------------------------------
// The oracle and the planted faults

#[test]
fn oracle_has_no_difference_without_a_fault() {
    let report = replay::replay();
    assert!(report.problems.is_empty(), "{}", report.problems.join("\n"));
    assert!(
        report.mismatches.is_empty(),
        "{} differences:\n{}",
        report.mismatches.len(),
        report.mismatches.join("\n")
    );
    assert!(report.total() > 1000);
}

/// The oracle lines that differ under `fault`, counted by case group (the `[group]` of each
/// mismatch); the replay must report no inconsistency of its own.
fn mismatches_with(fault: Fault) -> std::collections::BTreeMap<String, usize> {
    let report = with_fault(fault, replay::replay);
    assert!(report.problems.is_empty(), "{}", report.problems.join("\n"));
    let mut by_group = std::collections::BTreeMap::new();
    for m in &report.mismatches {
        let group = m
            .strip_prefix('[')
            .and_then(|r| r.split_once(']'))
            .map_or("?", |(g, _)| g);
        *by_group.entry(group.to_owned()).or_insert(0) += 1;
    }
    eprintln!(
        "{fault:?}: {} of {} oracle lines differ; by group: {by_group:?}",
        report.mismatches.len(),
        report.total(),
    );
    by_group
}

/// A planted fault is caught exactly as recorded (W8 leftovers, L6): the oracle lines that
/// differ, counted per case group, are exactly `expected` (every group named, every count); every
/// other line still equals real Lean's.
fn assert_caught(fault: Fault, expected: &[(&str, usize)]) {
    let got = mismatches_with(fault);
    let want: std::collections::BTreeMap<String, usize> = expected
        .iter()
        .map(|(g, n)| ((*g).to_owned(), *n))
        .collect();
    assert!(!want.is_empty(), "a planted fault must break something");
    assert_eq!(got, want, "{fault:?}: differing oracle lines by group");
}

/// Planted: longest match replaced by first match.
#[test]
fn planted_first_match_is_caught() {
    assert_caught(
        Fault::FirstMatch,
        &[
            ("comments", 1),
            ("dotted", 3),
            ("ident-chars", 1),
            ("more-idents", 1),
            ("more-names", 1),
            ("more-symbols", 4),
            ("numbers", 2),
            ("pre-mixed", 4),
            ("pre-postfix", 3),
            ("pre-prefix-of-token", 10),
            ("rv-lx-ident", 2),
            ("rv-lx-numbers", 1),
            ("rv-lx-symbols", 10),
            ("rv-lx-symbols-ws", 2),
            ("symbols", 61),
            ("w8b-after-dot", 1),
            ("w8b-cache", 3),
            ("w8b-eoi", 11),
            ("w8b-keywords", 19),
            ("w8b-leaf", 3),
            ("w8b-multibyte", 1),
            ("w8b-symbols", 18),
            ("w8b-trivia", 12),
        ],
    );
}

/// Planted: `>` instead of `≥` in isToken.
#[test]
fn planted_ident_wins_tie_is_caught() {
    assert_caught(
        Fault::IdentWinsTie,
        &[
            ("fix-lx-dotted-token", 2),
            ("more-idents", 1),
            ("pre-dotted-tokens", 2),
            ("pre-identlike", 2),
            ("pre-mixed", 1),
            ("pre-prefix-of-token", 1),
            ("rv-lx-literals", 2),
            ("rv-lx-symbols-ws", 1),
            ("w8b-cache", 9),
            ("w8b-keywords", 26),
            ("w8b-leaf", 4),
            ("w8b-multibyte-tie", 2),
        ],
    );
}

/// Planted: trivia on the wrong side.
#[test]
fn planted_trailing_as_leading_is_caught() {
    assert_caught(
        Fault::TrailingAsLeading,
        &[
            ("comments", 12),
            ("dotted", 44),
            ("fix-lx-dotted-token", 4),
            ("fix-lx-numbers", 3),
            ("ident-chars", 46),
            ("letter-like", 48),
            ("literals", 34),
            ("more-chars", 5),
            ("more-idents", 20),
            ("more-names", 12),
            ("more-numbers", 11),
            ("more-strings", 8),
            ("more-symbols", 11),
            ("more-ws", 6),
            ("numbers", 39),
            ("pre-dotted-tokens", 13),
            ("pre-identlike", 13),
            ("pre-local", 2),
            ("pre-mixed", 18),
            ("pre-postfix", 15),
            ("pre-prefix-of-token", 12),
            ("pre-scoped", 1),
            ("pre-scoped-open", 2),
            ("rv-lx-ident", 5),
            ("rv-lx-literals", 5),
            ("rv-lx-numbers", 1),
            ("rv-lx-symbols", 33),
            ("rv-lx-symbols-ws", 8),
            ("symbols", 152),
            ("w8b-after-dot", 34),
            ("w8b-cache", 20),
            ("w8b-eoi", 51),
            ("w8b-gaps", 10),
            ("w8b-keywords", 76),
            ("w8b-leaf", 58),
            ("w8b-multibyte", 61),
            ("w8b-multibyte-tie", 15),
            ("w8b-raw", 33),
            ("w8b-symbols", 53),
            ("w8b-trivia", 47),
            ("w8b-ws-errors", 24),
        ],
    );
}

/// Planted: a cache that checks forbidden tokens.
#[test]
fn planted_forbidden_check_on_cache_hit_is_caught() {
    assert_caught(Fault::CacheChecksForbidden, &[("w8b-cache", 5)]);
}

/// Planted: Rust's is_whitespace.
#[test]
fn planted_unicode_whitespace_is_caught() {
    assert_caught(
        Fault::UnicodeWhitespace,
        &[("more-ws", 5), ("w8b-ws-errors", 2)],
    );
}

/// Planted: a cache hit inside the cached token's range.
#[test]
fn planted_cache_range_is_caught() {
    assert_caught(Fault::CacheRange, &[("w8b-cache", 16)]);
}

/// Planted: a reader without token cache.
#[test]
fn planted_missing_token_cache_is_caught() {
    assert_caught(Fault::NoTokenCache, &[("w8b-cache", 18)]);
}
