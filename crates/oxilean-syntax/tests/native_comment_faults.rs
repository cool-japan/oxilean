//! **The planted fault of the native family `comment`** (gate G-ORC of the W10 native design:
//! "comment (S0c2): one message string swapped"; decision N2.6). Feature `instrument-faults`.
//!
//! The fault is `EngineFault::Native { family: "comment", fault: "message-swapped" }`
//! (`oxilean_syntax::native::faults`): `commentBodyFn` reports a documentation comment without
//! its closing delimiter with the whitespace reader's tab message instead of
//! `unterminated comment`. The cases it must break are written below before its first run.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::cases::{read_dir, OUT_FILE};
use harness::oracle::{parse_answers, replay, Outcome};
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::faults::{COMMENT, MESSAGE_SWAPPED};
use std::collections::BTreeSet;

/// The cases of `comment/A0` the fault must break, written before the first run (2026-12-08)
/// from real Lean's answers and the author's labels, not from the code under test: the 55 cases
/// whose `R` line carries the error `unterminated comment`, without
///
/// * the 14 whose message is the whitespace reader's (the author's labels
///   `DCO-ws-unterminated`, 6 cases, and the 3 of the amendment below: an unterminated block
///   comment in the opener's trailing whitespace; `DCC-ws-error-unterminated`, 5 cases: one
///   after the closing delimiter; `Basic.lean:585` with `pushMissingOnError := false`, so
///   Lean's stack has no `missing` there), which `commentBodyFn` does not raise, and
/// * `cm-w-doc-verso-opt-true-unterminated`, which reaches the Verso body (a named gap, not a
///   line).
///
/// The others are the failures of `commentBodyFn`'s own `finishCommentBlock`
/// (`Term.lean:161-162`; a `commentBody` node over `missing` in Lean's stack): cases of the
/// author's label `CB-finish-error`, and 23 more that the author filed under the label of the
/// place where the scan ended (`FCB-eoi-start`, `FCB-dash-eoi`, `FCB-slash-eoi`, `FCB-open`,
/// `CB-pending`).
///
/// **Amended after the first run** (2026-12-08; the list written before it had 43 ids, the run
/// broke 40 of them and nothing else): `cm-w-doc-cut-then-unterminated`,
/// `cm-w-doc-cut-nested-unterminated` and `cm-w-doc-nested-160-unterminated` were taken from
/// the label `CB-finish-error`, but real Lean's answer for each is the stack
/// `(docComment "/--")` without a `commentBody` node: their unterminated block comment follows
/// the opener directly (`"/-- /- c"`), so the opener's own whitespace scan fails
/// (`Term.lean:33-34`) and `commentBodyFn` never runs. The author's labels of these three
/// cases (`CB-finish-error`, `DCO-trailing-cut`) name branches Lean does not take for them
/// (reported; the author's file is not edited). The rule "a `commentBody` node over `missing`
/// in Lean's stack" gives exactly the 40 below (counted from `cases.out`).
const BROKEN: &[&str] = &[
    // Label `CB-finish-error`.
    "cm-cb-empty",
    "cm-cb-nested-unterminated",
    "cm-cb-no-closer",
    "cm-cb-dash-at-end",
    "cm-cb-slash-at-end",
    "cm-cb-uni-unterminated-2",
    "cm-cb-start-at-end",
    "cm-cb-end-splits-closer",
    "cm-do-then-body-eoi",
    "cm-w-doc-unterminated",
    "cm-w-doc-eoi-after-open",
    "cm-w-doc-eoi-after-open-space",
    "cm-w-doc-long-unterminated",
    "cm-w-mod-unterminated",
    "cm-w-mod-eoi-after-open",
    "cm-w-plain-doc-unterminated",
    "cm-w-doc-slash-dash-slash-only",
    // The same branch under the label of where the scan ended.
    "cm-cb-dash-only",
    "cm-cb-end-before-closer",
    "cm-cb-end-before-slash",
    "cm-cb-end-start-eq",
    "cm-cb-end-zero",
    "cm-cb-long-unterminated",
    "cm-cb-nested-160-unterminated",
    "cm-cb-nested-unterminated-inner",
    "cm-cb-open-opener-chain",
    "cm-cb-pending-empty",
    "cm-cb-pending-unterminated",
    "cm-cb-slash-dash-slash",
    "cm-cb-slash-only",
    "cm-cb-start-after-closer",
    "cm-cb-start-beyond-end",
    "cm-cb-start-in-closer",
    "cm-cb-uni-after-dash-end",
    "cm-cb-uni-unterminated-3",
    "cm-cb-uni-unterminated-4",
    "cm-w-doc-dash-eoi",
    "cm-w-doc-end-split",
    "cm-w-doc-slash-eoi",
    "cm-w-mod-end-split",
];

/// The ids of the cases of `comment/A0` whose line differs from real Lean's, and the number of
/// cases at a gap.
fn different_and_gaps() -> (BTreeSet<String>, usize) {
    let dir = common::fixtures_dir()
        .join("native")
        .join("comment")
        .join("A0");
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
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

/// With the fault on, exactly [`BROKEN`] differ from real Lean; with it off, none does. No case
/// is at a gap: the 12 that stopped at the Verso gap replay since the merge of the native family
/// `verso` ported `versoCommentBody` (`tests/native_comment.rs`, 555 identical; this pin was
/// left at 12 by that merge and found by the whole planted-fault suite, w10-m-verso-rest).
#[test]
fn message_swapped_breaks_the_unterminated_bodies() {
    let expected: BTreeSet<String> = BROKEN.iter().map(|id| (*id).to_owned()).collect();
    assert_eq!(expected.len(), 40, "the list has every id once");
    assert_eq!(different_and_gaps(), (BTreeSet::new(), 0), "fault off");
    let fault = EngineFault::Native {
        family: COMMENT,
        fault: MESSAGE_SWAPPED,
    };
    let (different, gaps) = with_fault(fault, different_and_gaps);
    eprintln!(
        "comment/message-swapped: {} cases differ, {gaps} at a gap",
        different.len()
    );
    assert_eq!(gaps, 0, "no case at a gap since the Verso merge");
    assert_eq!(
        different.difference(&expected).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "broken but not expected"
    );
    assert_eq!(
        expected.difference(&different).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "expected but not broken"
    );
}
