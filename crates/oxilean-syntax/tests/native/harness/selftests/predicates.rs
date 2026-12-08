//! Tests of the character predicates in the case language (W10 step S0e; included by
//! `tests/native_harness.rs` only).
//!
//! * The predicates of Lean's `Char` on the source side
//!   ([`oxilean_syntax::native::registry::CHAR_PREDICATES`]) against **real Lean over every
//!   Unicode scalar value**: `fixtures/char_predicates/table.lean` prints, per predicate, the
//!   number of scalar values examined and the code points for which it holds; its output with
//!   the pinned Lean is `table.out`.
//! * A predicate **a family declares** and a helper that **takes** a predicate, against real
//!   Lean's lines of the self-check (`x-pred-*`). The family here is a test family: it declares
//!   `Lean.Doc.Parser.isRefNameChar` and Verso's private `expectFn`, written from
//!   `Lean/DocString/Parser.lean` for these tests (the Verso track declares its own), and one
//!   made-up predicate under a mangled private name.

use super::super::harness::expr::{eval_text, hiding_families, with_families, EvalError};
use super::super::harness::oracle::{outcome, token_table, Outcome};
use oxilean_syntax::grammar::{CompileError, Value};
use oxilean_syntax::native::registry::{
    self, fn_value, predicate, CharPredicate, Family, FnArgs, HelperDef,
};
use oxilean_syntax::parser::{Parser, ParserContext, ParserState};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

const EXPECT_FN: &str = "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.expectFn";
const REF_NAME_CHAR: &str = "Lean.Doc.Parser.isRefNameChar";
const HTML_TAG_CHAR: &str =
    "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.tagName.isTagNameChar";

/// A predicate under a mangled private name (made up for the tests of the reader; no Lean
/// behind it).
/// A character predicate of `Lean/DocString/Parser.lean` (:2166, private) that no family declares.
const UNDECLARED_PRED: &str =
    "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.isGrowableVersoDelimiter";
const PRIVATE_PRED: &str = "_private.Test.Preds.0.Test.Preds.isStar";

fn is_star(c: char) -> bool {
    c == '*'
}

fn star(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    predicate(a, is_star)
}

/// `Lean.Doc.Parser.isRefNameChar` (`Lean/DocString/Parser.lean:129-131`).
fn is_ref_name_char(c: char) -> bool {
    !matches!(c, '[' | ']' | '^' | '\\' | '\n' | '\t')
}

/// `describeChar` (`Lean/DocString/Parser.lean:68-71`).
fn describe_char(ch: char) -> String {
    match ch {
        '\n' => "newline".to_owned(),
        '\t' => "tab".to_owned(),
        ch => format!("'{ch}'"),
    }
}

/// `expectFn p expected` (`Lean/DocString/Parser.lean:77-81`): one character that satisfies
/// `p`; otherwise the error describes the character and expects `expected`.
fn expect_fn(p: &CharPredicate, expected: &str, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    if c.input.at_end(i) {
        s.mk_eoi_error(vec![expected.to_owned()]);
    } else if p(c.input.get(i)) {
        s.next(&c.input, i);
    } else {
        let unexpected = format!("unexpected {}", describe_char(c.input.get(i)));
        s.mk_unexpected_error(&unexpected, vec![expected.to_owned()], true);
    }
}

/// The helper declaration of `expectFn`: the predicate of its first argument through
/// [`FnArgs::char_pred`].
fn expect_builder(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    let (p, expected) = (a.char_pred(0)?, a.s(1)?.to_owned());
    Ok(fn_value(Arc::new(
        move |c: &ParserContext, s: &mut ParserState| expect_fn(&p, &expected, c, s),
    )))
}

/// The predicate declaration of `isRefNameChar`.
fn ref_name_char(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    predicate(a, is_ref_name_char)
}

const EXPECT_DEF: HelperDef = HelperDef {
    name: EXPECT_FN,
    lean: "Lean/DocString/Parser.lean:77-81",
    build: expect_builder,
};

static WITH_PREDICATES: Family = Family {
    name: "test",
    natives: &[],
    fn_maps: &[],
    helpers: &[
        HelperDef {
            name: REF_NAME_CHAR,
            lean: "Lean/DocString/Parser.lean:129-131",
            build: ref_name_char,
        },
        EXPECT_DEF,
        HelperDef {
            name: PRIVATE_PRED,
            lean: "Test/Preds.lean:1",
            build: star,
        },
    ],
};

/// The same family with the predicate's declaration taken out.
static WITH_EXPECT_ALONE: Family = Family {
    name: "test",
    natives: &[],
    fn_maps: &[],
    helpers: &[EXPECT_DEF],
};

/// The outcomes of the self-check cases `x-pred-*` (by id) on this thread.
fn predicate_outcomes() -> BTreeMap<String, Outcome> {
    let cases = super::super::selfcheck_cases();
    let answers = super::super::selfcheck_answers();
    let tokens = token_table(
        answers
            .tokens
            .as_ref()
            .unwrap_or_else(|| panic!("the self-check has a T line"))
            .iter()
            .map(String::as_str),
    );
    cases
        .iter()
        .filter(|c| c.id.starts_with("x-pred-"))
        .map(|c| (c.id.clone(), outcome(c, &tokens, &answers)))
        .collect()
}

fn expected(rows: &[(&str, Outcome)]) -> BTreeMap<String, Outcome> {
    rows.iter()
        .map(|(id, o)| ((*id).to_owned(), o.clone()))
        .collect()
}

/// Expected, written before the first run (real Lean's lines for the twelve cases are in the
/// self-check's `cases.out`):
///
/// * without a family: the cases through a function of the token reader with a predicate of
///   Lean's `Char` or of the grammar data are ordinary cases (identical); the six through the
///   private `expectFn` have no port, named by `expectFn`; the two that pass the undeclared
///   `isRefNameChar` to a function of the token reader have no port, **named by the predicate**;
/// * with both declarations: all twelve are identical to real Lean;
/// * with the predicate's declaration taken out: the cases that name it are "no port" again by
///   the predicate's name, in a function of the token reader and in the helper; the other
///   helper cases stay identical.
#[test]
fn predicates_replay_real_lean_in_both_positions() {
    let same = Outcome::Identical;
    let no_expect = Outcome::Unported(EXPECT_FN.to_owned());
    let no_predicate = Outcome::Unported(REF_NAME_CHAR.to_owned());
    let without = expected(&[
        ("x-pred-digit-builtin", same.clone()),
        ("x-pred-alpha-builtin", same.clone()),
        ("x-pred-ws-builtin", same.clone()),
        ("x-pred-digit-helper", no_expect.clone()),
        ("x-pred-alpha-helper", no_expect.clone()),
        ("x-pred-ws-helper", no_expect.clone()),
        ("x-pred-declared-builtin", no_predicate.clone()),
        ("x-pred-declared-builtin-stop", no_predicate.clone()),
        ("x-pred-declared-helper", no_expect.clone()),
        ("x-pred-declared-helper-ok", no_expect.clone()),
        ("x-pred-engine-value", same.clone()),
        ("x-pred-engine-value-helper", no_expect.clone()),
    ]);
    let all: BTreeMap<String, Outcome> = without
        .keys()
        .map(|id| (id.clone(), same.clone()))
        .collect();
    assert_eq!(all.len(), 12);
    // Since the merge of the native family `verso` (2026-12-08), which declares
    // `isRefNameChar` and `expectFn` itself, the state without a declaration is set up by
    // hiding that family on the thread ([`hiding_families`]).
    hiding_families(&["verso"], || {
        assert_eq!(predicate_outcomes(), without, "no test family");
        assert_eq!(
            with_families(&[&WITH_PREDICATES], predicate_outcomes),
            all,
            "both declarations"
        );
        let mut alone = all.clone();
        for id in [
            "x-pred-declared-builtin",
            "x-pred-declared-builtin-stop",
            "x-pred-declared-helper",
            "x-pred-declared-helper-ok",
        ] {
            alone.insert(id.to_owned(), no_predicate.clone());
        }
        assert_eq!(
            with_families(&[&WITH_EXPECT_ALONE], predicate_outcomes),
            alone,
            "the predicate's declaration taken out"
        );
        assert_eq!(predicate_outcomes(), without, "after with_families");
    });
    // Outside the hide Verso's own declarations give real Lean's twelve lines (expectation
    // written in the progress log of w10-m-verso-rest before the run).
    assert_eq!(predicate_outcomes(), all, "the family verso");
}

/// Expected, written before the first run: in the case language a declared predicate is a
/// value of its own kind, found by name like a helper (also under a mangled private name:
/// added 09:42 after the first green run, its expectation written before its run); applied to
/// an argument it is the arity error of its declaration; a function of the token reader and a
/// helper refuse a value that is no predicate with an error that names the value (not "no
/// port").
#[test]
fn a_predicate_in_the_case_language() {
    let compiler = crate::engine::oracle::compiler();
    let other = |text: &str| -> String {
        match eval_text(compiler, text) {
            Err(EvalError::Other(e)) => e,
            got => panic!("{text}: expected an error, got {got:?}"),
        }
    };
    for text in [
        "takeWhileFn Char.isDigit",
        "takeUntilFn Char.isWhitespace",
        "satisfyFn Char.isAlpha \"letter\"",
        &format!("takeWhile1Fn ({HTML_TAG_CHAR} : Char → Bool) \"tag\""),
    ] {
        let value = eval_text(compiler, text);
        assert!(matches!(value, Ok(Value::Parser(_))), "{text}: {value:?}");
    }
    // A predicate no family declares is "no port", named. It was `isRefNameChar` until the
    // merge of the native family `verso` (2026-12-08) declared that one (outside the test
    // families it is a predicate now); since then the private `isGrowableVersoDelimiter`
    // (`Lean/DocString/Parser.lean:2166`), which the family does not declare.
    assert_eq!(
        eval_text(compiler, &format!("satisfyFn {UNDECLARED_PRED} \"x\"")).err(),
        Some(EvalError::NoPort(UNDECLARED_PRED.to_owned()))
    );
    let declared = eval_text(compiler, &format!("satisfyFn {REF_NAME_CHAR} \"x\""));
    assert!(matches!(declared, Ok(Value::Parser(_))), "{declared:?}");
    let private_text = format!("takeWhileFn ({PRIVATE_PRED} : Char → Bool)");
    assert_eq!(
        eval_text(compiler, &private_text).err(),
        Some(EvalError::NoPort(PRIVATE_PRED.to_owned()))
    );
    with_families(&[&WITH_PREDICATES], || {
        // A predicate declared under a mangled private name: written with its type, like any
        // private name.
        let private = eval_text(compiler, &private_text);
        assert!(matches!(private, Ok(Value::Parser(_))), "{private:?}");
        match eval_text(compiler, PRIVATE_PRED) {
            Ok(value) => assert_eq!(value.as_char_pred().map(|(n, _)| n), Ok(PRIVATE_PRED)),
            Err(e) => panic!("{PRIVATE_PRED}: {e}"),
        }
        let bare = eval_text(compiler, REF_NAME_CHAR);
        match &bare {
            Ok(value) => {
                assert_eq!(value.as_char_pred().map(|(n, _)| n), Ok(REF_NAME_CHAR));
                let holds = registry::char_predicate(value).unwrap_or_else(|e| panic!("{e}"));
                assert!(holds('é') && !holds('^'));
            }
            Err(e) => panic!("{REF_NAME_CHAR}: {e}"),
        }
        // Under `open Lean Parser` the short name means the same declaration.
        let short = eval_text(compiler, "satisfyFn Doc.Parser.isRefNameChar \"x\"");
        assert!(matches!(short, Ok(Value::Parser(_))), "{short:?}");
        let applied = other(&format!("{REF_NAME_CHAR} 'a'"));
        assert!(applied.contains(REF_NAME_CHAR), "{applied}");
        let helper = eval_text(
            compiler,
            &format!("{EXPECT_FN} {REF_NAME_CHAR} \"name char\""),
        );
        assert!(matches!(helper, Ok(Value::Parser(_))), "{helper:?}");
        // A helper that takes a predicate, given something else.
        let wrong = other(&format!("{EXPECT_FN} \"x\" \"y\""));
        assert!(wrong.contains("Str(\"x\") as Char → Bool"), "{wrong}");
    });
    // A function of the token reader given a value that is no predicate.
    let string = other("takeWhileFn \"abc\"");
    assert!(string.contains("Str(\"abc\") as Char → Bool"), "{string}");
    let syntax_predicate = other("takeWhileFn Lean.Parser.Term.isIdent");
    assert!(
        syntax_predicate.contains("NativeFn(Lean.Parser.Term.isIdent) as Char → Bool"),
        "{syntax_predicate}"
    );
}

// --- Lean's `Char` predicates over every Unicode scalar value ---------------------------------

fn table_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("native")
        .join("harness")
        .join("fixtures")
        .join("char_predicates")
}

/// The `P` lines of real Lean's table: predicate name → (scalar values examined, the code
/// points for which the predicate holds).
fn lean_table(text: &str) -> BTreeMap<String, (usize, BTreeSet<u32>)> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let ["P", name, seen, hits] = fields.as_slice() else {
            panic!("not a P line of the table: {line:?}");
        };
        let seen: usize = seen.parse().unwrap_or_else(|e| panic!("{line:?}: {e}"));
        let hits: BTreeSet<u32> = hits
            .split(' ')
            .filter(|h| !h.is_empty())
            .map(|h| h.parse().unwrap_or_else(|e| panic!("{h:?}: {e}")))
            .collect();
        assert!(
            out.insert((*name).to_owned(), (seen, hits)).is_none(),
            "{name} twice"
        );
    }
    out
}

/// The scalar values examined and the code points for which `p` holds, over all of Unicode.
fn scan(p: &dyn Fn(char) -> bool) -> (usize, BTreeSet<u32>) {
    let mut seen = 0usize;
    let mut hits = BTreeSet::new();
    for n in 0..=0x10_FFFFu32 {
        if let Some(c) = char::from_u32(n) {
            seen += 1;
            if p(c) {
                hits.insert(n);
            }
        }
    }
    (seen, hits)
}

/// Expected, written before the first run (from `Init/Data/Char/Basic.lean:97-130`, not from
/// the Rust functions): 1,112,064 scalar values; `Char.isWhitespace` holds for 4 (tab, line
/// feed, carriage return, space), `Char.isAlpha` for 52, `Char.isDigit` for 10. Each predicate
/// of the registry, read by name through [`registry::char_predicate`] (the path a case takes)
/// and through [`registry::lean_char_predicate`], equals real Lean's table on every scalar
/// value; so does the engine's own reading of the two that are function values of the grammar
/// data (`Char.isAlpha`, `Char.isWhitespace`; added 09:45, expectation written before its
/// run). **Planted faults**: Rust's own `char::is_whitespace`, `char::is_alphabetic` and
/// `char::is_numeric` (Unicode properties) each differ from the table.
#[test]
fn the_predicates_of_char_equal_real_lean_over_unicode() {
    let text = std::fs::read_to_string(table_dir().join("table.out"))
        .unwrap_or_else(|e| panic!("table.out: {e}"));
    let table = lean_table(&text);
    let names: Vec<&str> = table.keys().map(String::as_str).collect();
    assert_eq!(names, ["Char.isAlpha", "Char.isDigit", "Char.isWhitespace"]);
    let mut declared: Vec<&str> = registry::CHAR_PREDICATES
        .iter()
        .map(|(n, _, _)| *n)
        .collect();
    declared.sort_unstable();
    assert_eq!(declared, names, "the registry's predicates of Lean's Char");
    for (name, count) in [
        ("Char.isWhitespace", 4),
        ("Char.isAlpha", 52),
        ("Char.isDigit", 10),
    ] {
        let (seen, hits) = &table[name];
        assert_eq!((*seen, hits.len()), (1_112_064, count), "{name} in Lean");
        let by_value: CharPredicate =
            registry::char_predicate(&Value::<Parser>::NativeFn(Arc::from(name)))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(scan(&*by_value), (*seen, hits.clone()), "{name} by value");
        let direct =
            registry::lean_char_predicate(name).unwrap_or_else(|| panic!("{name}: not declared"));
        assert_eq!(scan(&direct), (*seen, hits.clone()), "{name} direct");
    }
    // The engine's own reading of the two that are function values of the grammar data
    // (`engine::functions`, what a compiled parser of the grammar uses).
    for name in ["Char.isAlpha", "Char.isWhitespace"] {
        let (seen, hits) = &table[name];
        let value = Value::<Parser>::NativeFn(Arc::from(name));
        let engine = oxilean_syntax::engine::functions::char_predicate(&value)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            scan(&*engine),
            (*seen, hits.clone()),
            "{name} in the engine"
        );
    }
    // The planted faults.
    let faults: [(&str, registry::CharFn); 3] = [
        ("Char.isWhitespace", char::is_whitespace),
        ("Char.isAlpha", char::is_alphabetic),
        ("Char.isDigit", char::is_numeric),
    ];
    for (name, wrong) in faults {
        let (seen, hits) = &table[name];
        let (seen_wrong, hits_wrong) = scan(&wrong);
        assert_eq!(seen_wrong, *seen);
        assert!(
            hits_wrong.len() > hits.len() && hits_wrong.is_superset(hits),
            "{name}: Rust's Unicode test was not told apart from Lean's"
        );
    }
}

/// With `OXILEAN_LEAN_BIN`: real Lean on `table.lean` prints the stored `table.out`.
#[test]
fn char_predicate_table_regenerates() {
    let Some(lean) = std::env::var_os(crate::common::ENV_LEAN_BIN) else {
        eprintln!("skipped: {} is not set", crate::common::ENV_LEAN_BIN);
        return;
    };
    let output = std::process::Command::new(lean)
        .arg("table.lean")
        .env("LEAN_BACKTRACE", "0")
        .current_dir(table_dir())
        .output()
        .unwrap_or_else(|e| panic!("the Lean binary cannot be started: {e}"));
    assert!(
        output.status.success(),
        "Lean failed on table.lean: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stored = std::fs::read_to_string(table_dir().join("table.out"))
        .unwrap_or_else(|e| panic!("table.out: {e}"));
    assert!(
        String::from_utf8_lossy(&output.stdout) == stored,
        "real Lean's table differs from the stored table.out"
    );
    eprintln!(
        "char predicate table: regenerated, {} lines",
        stored.lines().count()
    );
}
