//! **The literal decoders against real Lean** (W9 instrument 2, K3; `src/syntax/lit.rs`).
//!
//! `tests/fixtures/str_lit_decode.lean` (Lean v4.37.0-rc1, toolchain only) prints, with inputs and
//! values as UTF-8 hex:
//!
//! * `D` lines: `Lean.Syntax.decodeStrLit` on edge texts: `\u` with four and with three
//!   hexadecimal digits, `\u{41}`, `\x41`, `\x4`, every quotable escape, string gaps after a line
//!   break, after a tab and before a no-break space, an invalid escape, unterminated texts, raw
//!   literals (also with unbalanced `#`), a text without its opening quote, the empty text, a
//!   surrogate escape;
//! * `N`, `S`, `C` lines: `decodeNatLitVal?` (separators, prefixes, a value beyond 64 bits),
//!   `decodeScientificLitVal?` and `decodeCharLit`;
//! * `P` lines: `runParserCategory` on literal texts (what the parser accepts: a gap only after a
//!   line break, `\u` with exactly four digits; and the value of what it accepts), here compared
//!   with [`run_parser_category`] in the toolchain environment of the shipped grammar;
//! * `O` lines: what `set_option` stores for such literals, standalone and with `in` (the scope
//!   ends after the command), compared with [`option_value_to_data_value`] on the value token
//!   of each `set_option` line of the fixture.
//!
//! The last test reruns real Lean with `OXILEAN_LEAN_BIN` (about 5 s) and requires the recorded
//! output.

mod common;

use oxilean_syntax::engine::core_env::core_engine;
use oxilean_syntax::engine::frontend::run_parser_category;
use oxilean_syntax::env::context::option_value_to_data_value;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{DataValue, InputContext, ParserModuleContext, DEFAULT_MAX_DEPTH};
use oxilean_syntax::syntax::lit::{
    decode_char_lit, decode_nat_lit_val, decode_scientific_lit_val, decode_str_lit, is_char_lit,
    is_str_lit, Nat,
};
use oxilean_syntax::syntax::Syntax;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const OUT: &str = include_str!("fixtures/str_lit_decode.out");
const LEAN: &str = include_str!("fixtures/str_lit_decode.lean");

/// The cases of each line kind the fixture has.
const CASES: [(&str, usize); 6] = [
    ("D", 34),
    ("N", 24),
    ("S", 14),
    ("C", 8),
    ("P", 14),
    ("O", 8),
];

fn hex(s: &str) -> String {
    common::hex(s)
}

/// The `<kind> <label> <input-hex> <rest>` lines of one kind.
fn lines(kind: &str) -> Vec<(String, String, String)> {
    OUT.lines()
        .filter_map(|l| {
            let mut f = l.splitn(4, ' ');
            (f.next()? == kind).then_some(())?;
            let label = f.next()?.to_owned();
            let input = common::decode_hex(f.next()?);
            Some((label, input, f.next().unwrap_or_default().to_owned()))
        })
        .collect()
}

#[test]
fn the_fixture_has_every_case() {
    for (kind, n) in CASES {
        let count = if kind == "O" {
            OUT.lines().filter(|l| l.starts_with("O ")).count()
        } else {
            lines(kind).len()
        };
        assert_eq!(count, n, "{kind} lines");
    }
}

/// The labels of one line kind whose value `decode` does not give as Lean does.
fn differing(kind: &str, decode: &dyn Fn(&str) -> String) -> BTreeSet<String> {
    lines(kind)
        .into_iter()
        .filter(|(_, input, want)| decode(input) != *want)
        .map(|(label, _, _)| label)
        .collect()
}

fn show_str(v: Option<String>) -> String {
    match v {
        None => "none".to_owned(),
        Some(v) => format!("some:{}", hex(&v)),
    }
}

fn show_nat(v: Option<Nat>) -> String {
    match v {
        None => "none".to_owned(),
        Some(n) => format!("some:{n}"),
    }
}

#[test]
fn string_literals_decode_as_real_lean_does() {
    let differ = differing("D", &|s| show_str(decode_str_lit(s)));
    assert!(differ.is_empty(), "{differ:#?}");
}

#[test]
fn numerals_scientific_and_char_literals_decode_as_real_lean_does() {
    let mut differ = differing("N", &|s| show_nat(decode_nat_lit_val(s)));
    differ.extend(differing("S", &|s| match decode_scientific_lit_val(s) {
        None => "none".to_owned(),
        Some((n, sign, e)) => format!("some:{n},{sign},{e}"),
    }));
    differ.extend(differing("C", &|s| match decode_char_lit(s) {
        None => "none".to_owned(),
        Some(c) => format!("some:{}", c as u32),
    }));
    assert!(differ.is_empty(), "{differ:#?}");
}

/// FAULT: the defects of the decoder copies this port replaced are caught as exactly the
/// cases they get wrong: `\u{…}` accepted (the copy in the tracker's options), raw literals not
/// recognised, numerals with `_` separators refused (the tracker's copy of `isNatLit?`).
#[test]
fn decoder_faults_are_caught_by_their_cases() {
    let set =
        |labels: &[&str]| -> BTreeSet<String> { labels.iter().map(|l| (*l).to_owned()).collect() };
    let brace_escape = |s: &str| {
        let fixed = s.replace("\\u{41}", "\\u0041");
        show_str(decode_str_lit(&fixed))
    };
    assert_eq!(differing("D", &brace_escape), set(&["d03"]));
    let no_raw = |s: &str| {
        if s.starts_with('r') {
            "none".to_owned()
        } else {
            show_str(decode_str_lit(s))
        }
    };
    assert_eq!(differing("D", &no_raw), set(&["d17", "d18", "d27", "d33"]));
    let no_separators = |s: &str| {
        if s.contains('_') {
            "none".to_owned()
        } else {
            show_nat(decode_nat_lit_val(s))
        }
    };
    assert_eq!(
        differing("N", &no_separators),
        set(&["n03", "n07", "n14", "n16", "n22"])
    );
}

/// The `P` cases: the category of each (the fixture's `pcase` calls).
fn p_categories() -> BTreeMap<String, String> {
    LEAN.lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("#eval pcase \"")?;
            let (label, rest) = rest.split_once("\" `")?;
            let (cat, _) = rest.split_once(' ')?;
            Some((label.to_owned(), cat.to_owned()))
        })
        .collect()
}

#[test]
fn the_parser_accepts_the_literals_real_lean_accepts() {
    let engine = core_engine().expect("the shipped grammar builds");
    let context = ParserModuleContext::new(Arc::new(engine.env.clone()));
    let cats = p_categories();
    let mut differ = Vec::new();
    for (label, input, want) in lines("P") {
        let cat = cats.get(&label).expect("a category for each case");
        let ictx = InputContext::new(&input, "<input>");
        let got =
            match run_parser_category(&context, &Name::mk_simple(cat), &ictx, DEFAULT_MAX_DEPTH) {
                Err(e) => format!("error {e}"),
                Ok(stx) => {
                    let v = match (is_str_lit(&stx), is_char_lit(&stx)) {
                        (Some(s), _) => format!("str:{}", hex(&s)),
                        (_, Some(c)) => format!("char:{}", c as u32),
                        _ => format!("kind:{}", stx.get_kind()),
                    };
                    format!("ok {v}")
                }
            };
        if got != want {
            differ.push(format!("{label} {input:?}: Lean {want}, ours {got}"));
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}

/// The `set_option` commands and `#optx` probes of the fixture, in order: the value text of
/// each `set_option` (a gap continues on the next line) and whether it is `… in`.
enum Step {
    Set {
        name: String,
        value: String,
        scoped_in: bool,
    },
    Probe(String),
}

fn steps() -> Vec<Step> {
    let lines: Vec<&str> = LEAN.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(rest) = line.strip_prefix("set_option ") {
            let (name, mut value) = rest.split_once(' ').expect("a name and a value");
            let mut text = value.to_owned();
            // A string gap: the literal goes on until its closing quote.
            while text.starts_with('"') && text.matches('"').count() < 2 {
                i += 1;
                text.push('\n');
                text.push_str(lines[i]);
            }
            value = &text;
            let (value, scoped_in) = match value.strip_suffix(" in") {
                Some(v) => (v.to_owned(), true),
                None => (value.to_owned(), false),
            };
            out.push(Step::Set {
                name: name.to_owned(),
                value,
                scoped_in,
            });
        } else if let Some(name) = line.strip_prefix("#optx ") {
            out.push(Step::Probe(name.to_owned()));
        }
        i += 1;
    }
    out
}

fn show(value: Option<&DataValue>) -> String {
    match value {
        Some(DataValue::OfString(s)) => format!("str {}", hex(s)),
        Some(DataValue::OfNat(n)) => format!("nat {n}"),
        Some(other) => format!("other {other:?}"),
        None => "none".to_owned(),
    }
}

/// The value node of a `set_option` value text: the term the toolchain parser reads.
fn value_node(engine_context: &ParserModuleContext, text: &str) -> Syntax {
    let ictx = InputContext::new(text, "<value>");
    let cat = if text.starts_with('"') || text.as_bytes()[0].is_ascii_digit() {
        "term"
    } else {
        panic!("a value of the fixture is a string or a numeral: {text:?}")
    };
    run_parser_category(
        engine_context,
        &Name::mk_simple(cat),
        &ictx,
        DEFAULT_MAX_DEPTH,
    )
    .unwrap_or_else(|e| panic!("{text:?}: {e}"))
}

#[test]
fn set_option_stores_what_real_lean_stores() {
    let engine = core_engine().expect("the shipped grammar builds");
    let context = ParserModuleContext::new(Arc::new(engine.env.clone()));
    let want: Vec<String> = OUT
        .lines()
        .filter_map(|l| l.strip_prefix("O "))
        .map(str::to_owned)
        .collect();
    let mut state: BTreeMap<String, DataValue> = BTreeMap::new();
    let mut scoped: Option<(String, Option<DataValue>)> = None;
    let mut got = Vec::new();
    for step in steps() {
        match step {
            Step::Set {
                name,
                value,
                scoped_in,
            } => {
                let v = option_value_to_data_value(&value_node(&context, &value));
                if scoped_in {
                    scoped = Some((name, v));
                } else if let Some(v) = v {
                    state.insert(name, v);
                }
            }
            Step::Probe(name) => {
                let value = match scoped.take() {
                    Some((n, v)) if n == name => v,
                    _ => state.get(&name).cloned(),
                };
                got.push(format!("{name} {}", show(value.as_ref())));
            }
        }
    }
    assert_eq!(got, want);
}

/// Real Lean prints the recorded output (skipped without `OXILEAN_LEAN_BIN`).
#[test]
fn str_lit_decode_fixture_is_what_real_lean_prints() {
    let Some(out) = common::run_lean_on_fixture("str_lit_decode.lean") else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    assert_eq!(out, OUT);
}
