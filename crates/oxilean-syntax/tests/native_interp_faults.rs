//! **The planted faults of the native family `interp`** (gate G-ORC of the W10 native design,
//! decision N2.6; required one: `interpolatedStrFn` builds the node when the term fails, which
//! breaks the `"a{x +}b"` case). Feature `instrument-faults`.
//!
//! Each fault is an `EngineFault::Native { family: "interp", fault }`
//! (`oxilean_syntax::native::interp::fault`) that `interpolatedStrFn`'s loop asks for. The set of
//! cases each must break is **written before the first run** as a rule over the oracle author's
//! files (the case's input and real Lean's recorded status, message and stack in `cases.out`; a first
//! version of the rules by label was too narrow: the labels name the author's intent, not every case a fault reaches), not over the
//! code under test:
//!
//! | fault | what it does | the cases it must break |
//! |---|---|---|
//! | `node-on-term-error` | builds the `interpolatedStrKind` node when `p` fails (`StrInterpolation.lean:35`) | every case labelled `P-brace-p-error` (bounds, not an exact set: see the test) |
//! | `brace-not-required` | takes the character after the term for `}` whatever it is (`:36-41`) | the cases whose recorded error is `expected '}'` |
//! | `brace-not-quotable` | `\{` is not a quotable escape (`:14-15`) | the cases whose input contains a `\{` escape |
//! | `chunk-after-brace` | the literal chunk after an interpolation starts after its `}` instead of at it (`:38`, `parse i`) | the cases whose recorded tree has a literal chunk that starts with `}` |
//!
//! In every case the rule is applied to the cases that replay identically without the fault
//! (the cases at the engine's depth gap stay at their gap).

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::cases::{read_dir, NativeCase, OUT_FILE};
use harness::oracle::{parse_answers, replay, Answers, Outcome};
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::interp::fault;
use std::collections::BTreeSet;

/// The ids of the cases of `interp/AI1` (and the porter's own) whose line differs from real
/// Lean's, and the number of cases at a gap.
fn different_and_gaps() -> (BTreeSet<String>, usize) {
    let (cases, answers) = fixtures();
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let mut different = BTreeSet::new();
    let mut gaps = 0usize;
    for (case, outcome) in &results {
        match outcome {
            Outcome::Identical => {}
            Outcome::Different(..) => {
                different.insert(case.id.clone());
            }
            Outcome::Gap(..) => gaps += 1,
            other => panic!("{}: {other:?}", case.id),
        }
    }
    (different, gaps)
}

fn fixtures() -> (Vec<NativeCase>, Answers) {
    let dir = common::fixtures_dir()
        .join("native")
        .join("interp")
        .join("AI1");
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    (cases, answers)
}

/// The decoded text of field `n` of real Lean's `R` line of `id` (1 status, 4 message, 6 stack;
/// the text fields are hex).
fn recorded_text(answers: &Answers, id: &str, n: usize) -> String {
    let line = answers
        .lines
        .get(id)
        .unwrap_or_else(|| panic!("no R line for {id}"));
    let field = line.split('\t').nth(n).unwrap_or_default();
    if n == 2 {
        return field.to_owned();
    }
    let bytes: Vec<u8> = (0..field.len() / 2)
        .filter_map(|i| field.get(2 * i..2 * i + 2))
        .filter_map(|h| u8::from_str_radix(h, 16).ok())
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The decoded tree of real Lean's answer (the stack, field 7).
fn recorded_stack(answers: &Answers, id: &str) -> String {
    recorded_text(answers, id, 6)
}

/// With `fault` on, exactly the cases `rule` selects (among those identical without the fault)
/// differ from real Lean's line; with it off, none does.
fn fault_breaks(fault_id: &'static str, rule: impl Fn(&NativeCase, &Answers) -> bool) {
    let (cases, answers) = fixtures();
    let (baseline, gaps) = different_and_gaps();
    assert_eq!(baseline, BTreeSet::new(), "fault off: no case differs");
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let expected: BTreeSet<String> = results
        .iter()
        .filter(|(_, outcome)| matches!(outcome, Outcome::Identical))
        .filter(|(case, _)| rule(case, &answers))
        .map(|(case, _)| case.id.clone())
        .collect();
    assert!(!expected.is_empty(), "{fault_id}: the rule selects no case");
    let on = EngineFault::Native {
        family: fault::FAMILY,
        fault: fault_id,
    };
    let (different, gaps_on) = with_fault(on, different_and_gaps);
    eprintln!(
        "interp/{fault_id}: {} cases differ ({} expected), {gaps_on} at a gap ({gaps} without)",
        different.len(),
        expected.len()
    );
    assert_eq!(gaps_on, gaps, "the depth-gap cases stay at their gap");
    assert_eq!(
        different.difference(&expected).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{fault_id}: broken but not expected"
    );
    assert_eq!(
        expected.difference(&different).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{fault_id}: expected but not broken"
    );
}

/// Whether the case carries the branch label.
fn labelled(case: &NativeCase, label: &str) -> bool {
    case.covers.iter().any(|l| l == label)
}

/// Whether `text` has a backslash that escapes a `{` (a doubled backslash escapes itself).
fn has_brace_escape(text: &str) -> bool {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.next() == Some('{') {
            return true;
        }
    }
    false
}

#[test]
fn node_on_term_error_breaks_the_term_failures() {
    // Real Lean returns the state without the node when `p` fails. Which cases that reaches is
    // not a one-line rule over the recorded answers (an error of an escape inside the term and
    // one of the outer literal look alike in the tree), so the rule is a pair of bounds, both
    // from the author's files: every case labelled `P-brace-p-error` (the term fails after `{`; not the
    // `is-n-160*` cases, which stop at the engine's depth gap) must break, and a case that breaks must have an error answer without a top-level
    // `interpolatedStrKind` node.
    let (cases, answers) = fixtures();
    let (baseline, _) = different_and_gaps();
    assert_eq!(baseline, BTreeSet::new(), "fault off: no case differs");
    let on = EngineFault::Native {
        family: fault::FAMILY,
        fault: fault::NODE_ON_TERM_ERROR,
    };
    let (different, _) = with_fault(on, different_and_gaps);
    let must: BTreeSet<&str> = cases
        .iter()
        .filter(|c| labelled(c, "P-brace-p-error") && !c.id.starts_with("is-n-160"))
        .map(|c| c.id.as_str())
        .collect();
    let is_node_less_error = |id: &str| {
        recorded_text(&answers, id, 2) == "error"
            && !recorded_stack(&answers, id)
                .lines()
                .any(|l| l.starts_with("(interpolatedStrKind"))
    };
    eprintln!(
        "interp/node-on-term-error: {} cases differ, {} must",
        different.len(),
        must.len()
    );
    assert!(!must.is_empty());
    let missing: Vec<&&str> = must.iter().filter(|id| !different.contains(**id)).collect();
    assert_eq!(missing, Vec::<&&str>::new(), "labelled but not broken");
    let stray: Vec<&String> = different
        .iter()
        .filter(|id| !is_node_less_error(id))
        .collect();
    assert_eq!(
        stray,
        Vec::<&String>::new(),
        "broken, but not an error without node"
    );
}

#[test]
fn brace_not_required_breaks_the_missing_closers() {
    // The error `expected '}'` of real Lean is raised only by that check.
    fault_breaks(fault::BRACE_NOT_REQUIRED, |case, answers| {
        recorded_text(answers, &case.id, 5) == "expected '}'"
    });
}

#[test]
fn brace_not_quotable_breaks_the_brace_escape() {
    // The input has a `\{` escape (the case's input is decoded text).
    fault_breaks(fault::BRACE_NOT_QUOTABLE, |case, _| {
        has_brace_escape(&case.input)
    });
}

#[test]
fn chunk_after_brace_breaks_the_later_chunks() {
    fault_breaks(fault::CHUNK_AFTER_BRACE, |case, answers| {
        recorded_stack(answers, &case.id).contains("(interpolatedStrLitKind \"}")
    });
}
