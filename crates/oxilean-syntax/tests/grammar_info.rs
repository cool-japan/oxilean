//! The information of the hand-written natives and combinator ports against real Lean.
//!
//! `tests/fixtures/grammar_info_fixture.lean` is run by Lean v4.37.0-rc1 and its data lines are
//! stored in `tests/fixtures/grammar_info_fixture.out`: first tokens, collected tokens (Lean's
//! order) and collected kinds (sorted) of a few parsers. The first test computes the same values
//! with `oxilean_syntax::grammar` (`natives`, `combinators`) and compares; the second, which runs
//! only when `OXILEAN_LEAN_BIN` names a Lean binary, regenerates the output and compares it with
//! the stored file (about 2 s with `import Lean`).

mod common;

use common::{decode_hex, run_lean_on_fixture};
use oxilean_syntax::grammar::combinators as comb;
use oxilean_syntax::grammar::{native_info, Value};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{FirstTokens, ParserInfo};
use std::sync::Arc;

const FIXTURE_OUT: &str = include_str!("fixtures/grammar_info_fixture.out");

fn native(name: &str, args: Vec<Value<ParserInfo>>) -> ParserInfo {
    native_info(&Name::dotted(name), &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn parser(p: ParserInfo) -> Value<ParserInfo> {
    Value::Parser(p)
}

fn string(s: &str) -> Value<ParserInfo> {
    Value::Str(Arc::from(s))
}

/// The Rust computation of each label of the fixture.
fn compute(label: &str) -> ParserInfo {
    let k = Name::dotted("K.k");
    match label {
        "mkAntiquot foo K false false" => comb::mk_antiquot("foo", &k, false, false),
        "mkAntiquot foo K true false" => comb::mk_antiquot("foo", &k, true, false),
        "mkAntiquot foo K false true" => comb::mk_antiquot("foo", &k, false, true),
        "mkAntiquot foo K true true" => comb::mk_antiquot("foo", &k, true, true),
        "mkAntiquotSplice K a b" => {
            comb::mk_antiquot_splice(&k, &comb::symbol("a"), &comb::symbol("b"))
        }
        "many a" => comb::many(&comb::symbol("a")),
        "optional a" => comb::optional(&comb::symbol("a")),
        "symbol spaced" => comb::symbol(" foo "),
        "nonReservedSymbol spaced" => comb::non_reserved_symbol(" foo ", false),
        "unicodeSymbol" => comb::unicode_symbol(" → ", " -> "),
        "strLit" => comb::str_lit(),
        "fieldIdx" => native("Lean.Parser.fieldIdx", vec![]),
        "hygieneInfoNoAntiquot" => native("Lean.Parser.hygieneInfoNoAntiquot", vec![]),
        "identNoAntiquot" => native("Lean.Parser.identNoAntiquot", vec![]),
        "numLitNoAntiquot" => native("Lean.Parser.numLitNoAntiquot", vec![]),
        "interpolatedStrNoAntiquot" => native(
            "Lean.Parser.interpolatedStrNoAntiquot",
            vec![parser(comb::symbol("x"))],
        ),
        "commentBody" => native("Lean.Parser.Command.commentBody", vec![]),
        "versoCommentBody" => native("Lean.Parser.Command.versoCommentBody", vec![]),
        "docCommentOpen" => native("Lean.Parser.Command.docCommentOpen", vec![string("/-- ")]),
        "Html content" => native("Lean.Html.Syntax.content", vec![]),
        other => panic!("no Rust computation for the fixture label {other:?}"),
    }
}

fn hex_list(field: &str) -> Vec<String> {
    field
        .split(',')
        .filter(|s| !s.is_empty())
        .map(decode_hex)
        .collect()
}

fn first_tokens(field: &str) -> FirstTokens {
    let tokens = |rest: &str| hex_list(rest).into_iter().map(Arc::from).collect();
    match field {
        "epsilon" => FirstTokens::Epsilon,
        "unknown" => FirstTokens::Unknown,
        other => match other.split_once(':') {
            Some(("tokens", rest)) => FirstTokens::Tokens(tokens(rest)),
            Some(("optTokens", rest)) => FirstTokens::OptTokens(tokens(rest)),
            _ => panic!("first tokens {other:?}"),
        },
    }
}

#[test]
fn natives_and_combinators_match_real_lean() {
    let mut checked = 0;
    for (line_no, line) in FIXTURE_OUT.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 5, "line {}: {line:?}", line_no + 1);
        let info = compute(fields[1]);
        assert_eq!(
            info.first_tokens,
            first_tokens(fields[2]),
            "{}: first tokens",
            fields[1]
        );
        let tokens: Vec<String> = info.tokens().iter().map(|t| t.to_string()).collect();
        assert_eq!(tokens, hex_list(fields[3]), "{}: tokens", fields[1]);
        let mut kinds: Vec<String> = info.kinds().iter().map(Name::to_string).collect();
        kinds.sort();
        assert_eq!(kinds, hex_list(fields[4]), "{}: kinds", fields[1]);
        checked += 1;
    }
    assert_eq!(checked, 20);
}

#[test]
fn fixture_is_what_real_lean_prints() {
    let Some(output) = run_lean_on_fixture("grammar_info_fixture.lean") else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let data: Vec<&str> = output.lines().filter(|l| l.starts_with("I\t")).collect();
    let stored: Vec<&str> = FIXTURE_OUT.lines().collect();
    assert_eq!(data, stored);
}
