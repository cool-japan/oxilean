//! **The replay test of the native family `verso`** (gates G-ORC and G-BR of the W10 native
//! design, decision N5.2 point 7), written after `tests/native_comment.rs` (the worked example).
//!
//! Step V1a ported the generic helpers of `Lean/DocString/Parser.lean:15-395`
//! (`src/native/verso/helpers.rs`): the function maps `ignoreFn`, `atomicFn'`, `withTrailing`
//! and `unlessLineEndConsumed`, and the helpers of `src/native/verso/helper_defs.rs` that the
//! oracle cases reach through `evalConst`. The native `versoCommentBody` stays `NotPorted` (V2
//! makes it `Partial`). Step V1b ported the position, error, marker and opener helpers of
//! `:396-836` (`src/native/verso/{position,errors,markers,lines}.rs`), the function maps
//! `withPositionHere` and `withNoPosition`, and declared the helpers its oracle cases name.
//! Step V1c ported the inline and block contexts with the parsers that read them, the
//! list-marker lookaheads and `setStartLeading` (`:1054-1106`, `:1407-1652`, `:1670-1678`;
//! `src/native/verso/{contexts,doc_start,list_lookahead}.rs`) and declared the helpers its
//! oracle cases name. Step V2 ported the skeleton (`Lean/Parser/Term.lean:61-120`,
//! `Lean/DocString/Parser.lean:1235, 1329-1386, 1749-1812, 2047-2160`;
//! `src/native/verso/{document,paragraph,stubs}.rs`): the native `versoCommentBody` is `Partial`,
//! and the 18 Lean functions it does not have yet are stubs that mark their part gap at Lean's
//! commit point (the stub rule of decision N6.3). Its author step is AV2; the cases of every
//! step that reach a stub are pinned to the step that ports the part. Step V3a ported
//! emphasis, bold, inline code, mathematics and the recovery helpers
//! (`Lean/DocString/Parser.lean:838-933, 1107-1232`; `src/native/verso/{inline,recovery}.rs`):
//! four parts fewer are stubs; its author step is AV3a. Step V3b ported links, footnotes, link
//! targets, images, roles and the arguments (`Lean/DocString/Parser.lean:939-1049, 1240-1326`;
//! `src/native/verso/{args,links}.rs`; four parts fewer, ten left) and turned the stubs
//! `blockCommandFn` and `footnoteRefFn` into rule-1 stubs; its author step is AV3b. Step V4
//! ported lists, description lists, block quotes, code blocks and directives
//! (`Lean/DocString/Parser.lean:1653-1660, 1681-1930`; `src/native/verso/{blocks,code_directive}.rs`;
//! six parts fewer, four left, all of step V5); its author step is AV4. Step V5 ported block
//! commands, link and footnote reference definitions, metadata blocks and `withPercents`
//! (`Lean/DocString/Parser.lean:1388-1393, 1567-1594, 1932-2038`; `src/native/verso/commands.rs`):
//! no stub is left and the native is `Ported`; its author step is AV5. Nestings deeper
//! than the native depth guard (decision N3.5) are pinned as `G-DEPTH`: Lean parses them.
//!
//! The fixtures are `tests/fixtures/native/verso/<author step>/`: the oracle author's
//! `cases.tsv`, `branches.tsv`, `antiquots.tsv` verbatim, the generated `cases.lean`, real
//! Lean's output `cases.out` and the porter's own `cases-port.tsv`.
//!
//! Cases of the author that need a function of a LATER Verso step are pinned by id with that
//! step in [`later::LATER`] (orchestrator's decision for V1a): exactly those are not
//! identical, each as `Unported` (the function has no port yet) or at a named gap (a function
//! map or native without a port); every other case gives real Lean's line.
//!
//! The list-marker lookaheads of V1c were checked before their callers existed through a test
//! family `probe` (the list functions of V4 as `nodeFn` over the lookahead, the list items a
//! named gap); step V4 ported the list functions and removed it (their cases replay through the
//! ports).
//!
//! The family's planted faults (gate G-ORC) are `tests/native_verso_faults.rs`.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;
#[path = "native/verso/later.rs"]
mod later;

use harness::cases::{read_dir, OUT_FILE};
use harness::oracle::{parse_answers, replay, Outcome};
use harness::steps::{answers_of, family_report, lean_variable, regenerate_family, Regenerated};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The family.
const FAMILY: &str = "verso";

fn family_dir() -> PathBuf {
    common::fixtures_dir().join("native").join(FAMILY)
}

/// The labels the author marks unreachable (`branches.tsv`, README "What could not be
/// covered").
const AV1A_EXEMPT: &[&str] = &[
    "AT-err-recovered-reset-unreachable",
    "CB-no-start-unreachable",
    "ELT-nonoriginal-unreachable",
];

/// The labels the author of AV1b marks unreachable (`branches.tsv`, README "What could not be
/// covered", points 2 and 3).
const AV1B_EXEMPT: &[&str] = &[
    "LB-equal-unreachable",
    "OLT-ord-unreachable",
    "ULT-ord-unreachable",
];

/// The labels the author of AV1c marks unreachable (`branches.tsv`, README "What could not be
/// covered", point 2).
const AV1C_EXEMPT: &[&str] = &[
    "FDS-skip-spaces-unreachable",
    "FDS-start-beyond-unreachable",
    "MCI-endpos-guard-unreachable",
    "MCI-loop-end-unreachable",
    "MCI-startpos-guard-unreachable",
    "OLM-nat-none-unreachable",
];

/// The labels the author of AV2 marks unreachable (`branches.tsv`, README "What could not be
/// covered", points 1-4).
const AV2_EXEMPT: &[&str] = &[
    "PARA-guard-nosubstring-unreachable",
    "PARA-guard-single-unreachable",
    "TL-rec-nonconsume-error-unreachable",
    "VCB-endpos-clamp-unreachable",
    "VCB-fail-notatend-only-unreachable",
];

/// The labels the author of AV3a marks unreachable (`branches.tsv`, README "What could not be
/// covered", points 1-3).
const AV3A_EXEMPT: &[&str] = &[
    "CD-atomic-content-unreachable",
    "CD-line-many-err-unreachable",
    "REWAP-skip-fails-unreachable",
];

/// The labels the author of AV3b marks unreachable (`branches.tsv`, README "What could not be
/// covered", point 5).
const AV3B_EXEMPT: &[&str] = &["LT-rewrite-none-unreachable"];

/// The labels the author of AV4 marks unreachable (`branches.tsv`, README "What could not be
/// covered", point 2).
const AV4_EXEMPT: &[&str] = &[
    "CB-withfence-internal-unreachable",
    "DV-withdelimiterAt-nopos-unreachable",
];

/// The author's cases of AV4 (`cases.tsv`).
const AV4_AUTHOR_CASES: usize = 17202;

/// The labels the author of AV5 marks unreachable (`branches.tsv`, README "What could not be
/// covered", point 3).
const AV5_EXEMPT: &[&str] = &["LR-trailing-junk-unreachable"];

/// The author's cases of AV5 (`cases.tsv`).
const AV5_AUTHOR_CASES: usize = 15734;

/// The author's cases of AV3b (`cases.tsv`).
const AV3B_AUTHOR_CASES: usize = 16026;

/// The author's cases of AV3a (`cases.tsv`).
const AV3A_AUTHOR_CASES: usize = 17364;

/// The author's cases of AV2 (`cases.tsv`).
const AV2_AUTHOR_CASES: usize = 5414;

/// The author's cases of AV1c (`cases.tsv`).
const AV1C_AUTHOR_CASES: usize = 2405;

/// The cases of AV1b that replay wrongly for a reason outside the family (S-SHARED). None since
/// the rest of the merge of the track (w10-m-verso-rest, 2026-12-08): the last one,
/// `v1b-ci-huge-nat` (`checkIndent 123456789012345678901234567890`; Lean's `Nat` is unbounded),
/// replays identical since the case language reads a natural of any size
/// ([`oxilean_syntax::grammar::Value::BigNat`]) and the port takes it
/// ([`oxilean_syntax::native::registry::NatArg`]). The other shared defects of the track were
/// removed at its merge: the escape `\r` (the html merge), the functions of Lean's parser
/// library and the application of function maps in the harness
/// (`harness::expr::LEAN_PARSER_LIBRARY`), and the `SyntaxStack.back` panics that the engine's
/// `orelseFnCore` recorded where Lean prints none (`src/engine/choice.rs`).
const AV1B_SHARED_DEFECTS: &[&str] = &[];

/// The standard error of AV1c: real Lean prints 55 `Option.get!` panics (`Substring.Raw.all` on
/// a range that is no slice of the text, and the like). Step V1c reproduced the 11 of the cases
/// that replayed then (counted in the progress log of w10-v1c); since step V2 every one of the 55
/// is reproduced (the 44 others come from `documentFn` and the doc comment wrappers at positions
/// inside a character or past the end).
const AV1C_PANICS: usize = 55;

/// The author's cases of AV1b (`cases.tsv`; the porter's cases are counted apart).
const AV1B_AUTHOR_CASES: usize = 3245;

/// The porter's cases (`cases-port.tsv`) that need a later step, as [`later::LATER`].
/// Empty since step V3a, which ported `recoverBlockAtErrPos` (the two cases
/// `v1a-port-atomic-recovered-reset` and `v1a-port-recovered-control` replay identical).
const PORT_LATER: &[(&str, &str, &str)] = &[];

/// Gates G-ORC and G-BR (labels) for the family. Expected, written before the first run
/// (2026-12-08 11:32, progress log of w10-v1a): the author's 988 cases plus the porter's; not
/// identical exactly the cases of [`later::LATER`] and [`PORT_LATER`], each `Unported` or at a
/// named gap; no case skipped, different or broken; 134 labels with the three exempt ones of
/// [`AV1A_EXEMPT`]; real Lean's two panic lines (`docEndWs` from inside a character,
/// `codeBoundarySpacesToWs` on an empty stack) reproduced; no antiquotation on either side.
#[test]
fn replay_agrees() {
    let report = family_report(&family_dir(), &answers_of(FAMILY));
    let failures: Vec<String> = report.failures();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        report
            .steps
            .iter()
            .map(|s| s.step.as_str())
            .collect::<Vec<_>>(),
        ["AV1a", "AV1b", "AV1c", "AV2", "AV3a", "AV3b", "AV4", "AV5"]
    );
    let step = report
        .step("AV1a")
        .unwrap_or_else(|| panic!("no step AV1a"));
    eprintln!(
        "verso/AV1a: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        step.cases,
        step.summary.identical,
        step.gap_counts(),
        step.summary.skipped,
        step.summary.unported,
        step.labels.labels,
        step.labels.exempt,
        step.stderr
    );
    let port_cases = read_dir(&family_dir().join("AV1a"))
        .unwrap_or_else(|e| panic!("{e}"))
        .len()
        - 988;
    assert_eq!(step.cases, 988 + port_cases);
    // The identical count is pinned by id in `only_later_steps_are_missing`.
    assert!(step.summary.identical <= step.cases - later::LATER.len() - PORT_LATER.len());
    assert_eq!(step.summary.skipped, BTreeMap::new());
    assert_eq!(step.labels.labels, 134);
    assert_eq!(step.labels.exempt, AV1A_EXEMPT);
    assert_eq!(step.stderr, Some(Ok(2)));
    let step = report
        .step("AV1b")
        .unwrap_or_else(|| panic!("no step AV1b"));
    eprintln!(
        "verso/AV1b: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        step.cases,
        step.summary.identical,
        step.gap_counts(),
        step.summary.skipped,
        step.summary.unported,
        step.labels.labels,
        step.labels.exempt,
        step.stderr
    );
    let port_cases = read_dir(&family_dir().join("AV1b"))
        .unwrap_or_else(|e| panic!("{e}"))
        .len()
        - AV1B_AUTHOR_CASES;
    assert_eq!(step.cases, AV1B_AUTHOR_CASES + port_cases);
    assert!(step.summary.identical <= step.cases - later::later_av1b().len());
    assert_eq!(step.summary.skipped, BTreeMap::new());
    assert_eq!(step.labels.labels, 157);
    assert_eq!(step.labels.exempt, AV1B_EXEMPT);
    // Real Lean printed nothing on standard error; the five `SyntaxStack.back` panics the
    // engine recorded before the merge (`orelseFnCore`) are gone.
    assert_eq!(step.stderr, Some(Ok(0)));
    let step = report
        .step("AV1c")
        .unwrap_or_else(|| panic!("no step AV1c"));
    eprintln!(
        "verso/AV1c: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        step.cases,
        step.summary.identical,
        step.gap_counts(),
        step.summary.skipped,
        step.summary.unported,
        step.labels.labels,
        step.labels.exempt,
        step.stderr
    );
    assert_eq!(step.cases, AV1C_AUTHOR_CASES);
    assert!(step.summary.identical <= step.cases - later::later_av1c().len());
    assert_eq!(step.summary.skipped, BTreeMap::new());
    assert_eq!(step.labels.labels, 76);
    assert_eq!(step.labels.exempt, AV1C_EXEMPT);
    assert_eq!(step.stderr, Some(Ok(AV1C_PANICS)));
    let step = report.step("AV2").unwrap_or_else(|| panic!("no step AV2"));
    eprintln!(
        "verso/AV2: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        step.cases,
        step.summary.identical,
        step.gap_counts(),
        step.summary.skipped,
        step.summary.unported,
        step.labels.labels,
        step.labels.exempt,
        step.stderr
    );
    assert_eq!(step.cases, AV2_AUTHOR_CASES);
    assert!(step.summary.identical <= step.cases - later::later_av2().len());
    assert_eq!(step.summary.skipped, BTreeMap::new());
    assert_eq!(step.labels.labels, 150);
    assert_eq!(step.labels.exempt, AV2_EXEMPT);
    // Real Lean's 22 `Option.get!` panics (four cases that start inside a character or past
    // the end, README of the author), all reproduced.
    assert_eq!(step.stderr, Some(Ok(22)));
    let step = report
        .step("AV3a")
        .unwrap_or_else(|| panic!("no step AV3a"));
    eprintln!(
        "verso/AV3a: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        step.cases,
        step.summary.identical,
        step.gap_counts(),
        step.summary.skipped,
        step.summary.unported,
        step.labels.labels,
        step.labels.exempt,
        step.stderr
    );
    let port_cases = read_dir(&family_dir().join("AV3a"))
        .unwrap_or_else(|e| panic!("{e}"))
        .len()
        - AV3A_AUTHOR_CASES;
    assert_eq!(step.cases, AV3A_AUTHOR_CASES + port_cases);
    assert!(step.summary.identical <= step.cases - later::later_av3a().len());
    assert_eq!(step.summary.skipped, BTreeMap::new());
    assert_eq!(step.labels.labels, 233);
    assert_eq!(step.labels.exempt, AV3A_EXEMPT);
    // Real Lean printed nothing on standard error (the author's README); since the merge the
    // engine records nothing either (the three `SyntaxStack.back` panics of `orelseFnCore`
    // before it: `av3a-nel-srl-eoi`, `-empty`, `-end-moved`).
    assert_eq!(step.stderr, Some(Ok(0)));
    let step = report
        .step("AV3b")
        .unwrap_or_else(|| panic!("no step AV3b"));
    eprintln!(
        "verso/AV3b: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        step.cases,
        step.summary.identical,
        step.gap_counts(),
        step.summary.skipped,
        step.summary.unported,
        step.labels.labels,
        step.labels.exempt,
        step.stderr
    );
    let port_cases = read_dir(&family_dir().join("AV3b"))
        .unwrap_or_else(|e| panic!("{e}"))
        .len()
        - AV3B_AUTHOR_CASES;
    assert_eq!(step.cases, AV3B_AUTHOR_CASES + port_cases);
    assert!(step.summary.identical <= step.cases - later::later_av3b().len());
    assert_eq!(step.summary.skipped, BTreeMap::new());
    assert_eq!(step.labels.labels, 265);
    assert_eq!(step.labels.exempt, AV3B_EXEMPT);
    // Real Lean printed nothing on standard error (the author's README).
    assert_eq!(step.stderr, Some(Ok(0)));
    let step = report.step("AV4").unwrap_or_else(|| panic!("no step AV4"));
    eprintln!(
        "verso/AV4: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        step.cases,
        step.summary.identical,
        step.gap_counts(),
        step.summary.skipped,
        step.summary.unported,
        step.labels.labels,
        step.labels.exempt,
        step.stderr
    );
    let port_cases = read_dir(&family_dir().join("AV4"))
        .unwrap_or_else(|e| panic!("{e}"))
        .len()
        - AV4_AUTHOR_CASES;
    assert_eq!(step.cases, AV4_AUTHOR_CASES + port_cases);
    assert!(step.summary.identical <= step.cases - later::later_av4().len());
    assert_eq!(step.summary.skipped, BTreeMap::new());
    assert_eq!(step.labels.labels, 238);
    assert_eq!(step.labels.exempt, AV4_EXEMPT);
    // Real Lean printed nothing on standard error (the author's README); since the merge the
    // engine records nothing either (the 19 `SyntaxStack.back` panics of `orelseFnCore` of the
    // direct `av4-sud-*` cases before it).
    assert_eq!(step.stderr, Some(Ok(0)));
    let step = report.step("AV5").unwrap_or_else(|| panic!("no step AV5"));
    eprintln!(
        "verso/AV5: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        step.cases,
        step.summary.identical,
        step.gap_counts(),
        step.summary.skipped,
        step.summary.unported,
        step.labels.labels,
        step.labels.exempt,
        step.stderr
    );
    let port_cases = read_dir(&family_dir().join("AV5"))
        .unwrap_or_else(|e| panic!("{e}"))
        .len()
        - AV5_AUTHOR_CASES;
    assert_eq!(step.cases, AV5_AUTHOR_CASES + port_cases);
    assert!(step.summary.identical <= step.cases - later::later_av5().len());
    assert_eq!(step.summary.skipped, BTreeMap::new());
    assert_eq!(step.labels.labels, 145);
    assert_eq!(step.labels.exempt, AV5_EXEMPT);
    // Real Lean printed nothing on standard error (the author's README).
    assert_eq!(step.stderr, Some(Ok(0)));
    assert_eq!(
        (&report.antiquots.agreed, &report.antiquots.pending),
        (&Vec::new(), &Vec::new())
    );
}

/// The replay of the step directory `step`: the ids of the cases that are not identical, each `Unported` or at a named gap,
/// and every other outcome that is not identical.
fn missing_of(step: &str) -> (BTreeSet<String>, Vec<String>) {
    let dir = family_dir().join(step);
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let mut missing = BTreeSet::new();
    let mut wrong = Vec::new();
    for (case, outcome) in &results {
        match outcome {
            Outcome::Identical => {}
            Outcome::Unported(_) | Outcome::Gap(..) => {
                missing.insert(case.id.clone());
            }
            other => wrong.push(format!("{step} {}: {other:?}", case.id)),
        }
    }
    (missing, wrong)
}

/// The cases of AV1a that are not identical, by id, are exactly the pinned ones, each
/// `Unported` or at a named gap.
#[test]
fn only_later_steps_are_missing() {
    let expected: BTreeSet<String> = later::LATER
        .iter()
        .chain(PORT_LATER)
        .map(|(id, _, _)| (*id).to_owned())
        .collect();
    assert_eq!(
        expected.len(),
        later::LATER.len() + PORT_LATER.len(),
        "every id once"
    );
    let (missing, wrong) = missing_of("AV1a");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let extra: Vec<&String> = missing.difference(&expected).collect();
    let fixed: Vec<&String> = expected.difference(&missing).collect();
    assert!(
        extra.is_empty() && fixed.is_empty(),
        "not identical but not pinned: {extra:?}; pinned but identical: {fixed:?}"
    );
}

/// The same for AV1b: exactly the cases of [`later::later_av1b`] are not identical (expected
/// written 2026-12-08 13:23 in the progress log of w10-v1b: 2073 of 3245, identical 1172; step
/// V1c ported `linebreakFn` and removed its 59 entries: 2014, identical 1231 less the two shared
/// defects).
#[test]
fn only_later_steps_are_missing_av1b() {
    let pinned = later::later_av1b();
    let expected: BTreeSet<String> = pinned.iter().map(|(id, _, _)| (*id).to_owned()).collect();
    assert_eq!(expected.len(), pinned.len(), "every id once");
    assert_eq!(pinned.len(), 0);
    let (missing, wrong) = missing_of("AV1b");
    let wrong_ids: Vec<&str> = wrong
        .iter()
        .filter_map(|w| w.split(' ').nth(1))
        .map(|id| id.trim_end_matches(':'))
        .collect();
    assert_eq!(wrong_ids, AV1B_SHARED_DEFECTS, "{}", wrong.join("\n"));
    let extra: Vec<&String> = missing.difference(&expected).collect();
    let fixed: Vec<&String> = expected.difference(&missing).collect();
    assert!(
        extra.is_empty() && fixed.is_empty(),
        "not identical but not pinned ({}): {extra:?}; pinned but identical ({}): {fixed:?}",
        extra.len(),
        fixed.len()
    );
}

/// The same for AV1c: exactly the cases of [`later::later_av1c`] are not identical (expected
/// written 2026-12-08 in the progress log of w10-v1c before the first replay: 1554 of 2405 (1543 after the 11 doc comments that fail in the opener were found by the first replay),
/// identical 851).
#[test]
fn only_later_steps_are_missing_av1c() {
    let pinned = later::later_av1c();
    let expected: BTreeSet<String> = pinned.iter().map(|(id, _, _)| (*id).to_owned()).collect();
    assert_eq!(expected.len(), pinned.len(), "every id once");
    assert_eq!(pinned.len(), 0);
    let (missing, wrong) = missing_of("AV1c");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let extra: Vec<&String> = missing.difference(&expected).collect();
    let fixed: Vec<&String> = expected.difference(&missing).collect();
    assert!(
        extra.is_empty() && fixed.is_empty(),
        "not identical but not pinned ({}): {extra:?}; pinned but identical ({}): {fixed:?}",
        extra.len(),
        fixed.len()
    );
}

/// The same for AV2: exactly the cases of [`later::later_av2`] are not identical (expected
/// written 2026-12-08 14:49 in the progress log of w10-v2 before the first replay, from Lean's
/// answers and the author's labels: 2710 identical, 2697 gaps, 7 unported; measured 2613, 2793
/// part gaps, 8 unported, 0 different or broken: doc comments whose Lean tree is a
/// `parseFailure` hide the construct a stub reaches, and labelled stub cases that fail before
/// the commit point replay identical; the log has the case-by-case comparison).
#[test]
fn only_later_steps_are_missing_av2() {
    let pinned = later::later_av2();
    let expected: BTreeSet<String> = pinned.iter().map(|(id, _, _)| (*id).to_owned()).collect();
    assert_eq!(expected.len(), pinned.len(), "every id once");
    // 11 at the depth limit; the twelfth, `av2-vcb-top-emptynull` (S-SHARED, `nullKind`), replays
    // identical since the case language knows the node kinds of Lean's prelude (the rest of the
    // merge, 2026-12-08).
    assert_eq!(pinned.len(), 11);
    let (missing, wrong) = missing_of("AV2");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let extra: Vec<&String> = missing.difference(&expected).collect();
    let fixed: Vec<&String> = expected.difference(&missing).collect();
    assert!(
        extra.is_empty() && fixed.is_empty(),
        "not identical but not pinned ({}): {extra:?}; pinned but identical ({}): {fixed:?}",
        extra.len(),
        fixed.len()
    );
}

/// The same for AV3a: exactly the cases of [`later::later_av3a`] are not identical, each at the
/// part gap of a stub of a later step (expected written 2026-12-08 15:20 in the progress log of
/// w10-v3a before the outcomes were read, from Lean's answers and the author's labels: 17163
/// identical, 201 part gaps; measured 16967 identical, 397 part gaps, 0 unported, different or
/// broken: the stubs of the later inline parts mark their gap at Lean's commit point in fuzz
/// and document cases whose Lean tree has no node of the part, because Lean's part fails after
/// that point or the document becomes a `parseFailure`).
#[test]
fn only_later_steps_are_missing_av3a() {
    let pinned = later::later_av3a();
    let expected: BTreeSet<String> = pinned.iter().map(|(id, _, _)| (*id).to_owned()).collect();
    assert_eq!(expected.len(), pinned.len(), "every id once");
    assert_eq!(pinned.len(), 3);
    let (missing, wrong) = missing_of("AV3a");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let extra: Vec<&String> = missing.difference(&expected).collect();
    let fixed: Vec<&String> = expected.difference(&missing).collect();
    assert!(
        extra.is_empty() && fixed.is_empty(),
        "not identical but not pinned ({}): {extra:?}; pinned but identical ({}): {fixed:?}",
        extra.len(),
        fixed.len()
    );
}

/// The same for AV3b: exactly the cases of [`later::later_av3b`] are not identical, each at the
/// part gap of a stub of a later step or at the named depth limit of the native guard (expected
/// written 2026-12-08 15:42 in the progress log of w10-v3b before the first replay, from Lean's
/// answers, ids and labels: 15866 identical, 100 part gaps, 60 at the depth limit; measured after
/// the rule-1 stubs of `blockCommandFn` and `footnoteRefFn`: 15872 identical, 97 part gaps, 57 at
/// the depth limit, 0 unported, different or broken; the progress log has the comparison).
#[test]
fn only_later_steps_are_missing_av3b() {
    let pinned = later::later_av3b();
    let expected: BTreeSet<String> = pinned.iter().map(|(id, _, _)| (*id).to_owned()).collect();
    assert_eq!(expected.len(), pinned.len(), "every id once");
    assert_eq!(pinned.len(), 57);
    let (missing, wrong) = missing_of("AV3b");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let extra: Vec<&String> = missing.difference(&expected).collect();
    let fixed: Vec<&String> = expected.difference(&missing).collect();
    assert!(
        extra.is_empty() && fixed.is_empty(),
        "not identical but not pinned ({}): {extra:?}; pinned but identical ({}): {fixed:?}",
        extra.len(),
        fixed.len()
    );
}

/// The same for AV4: exactly the cases of [`later::later_av4`] are not identical, each at the
/// part gap of a stub of step V5 or at the named depth limit of the native guard (expected
/// written 2026-12-08 16:13 in the progress log of w10-v4 before the first replay, from ids and
/// labels: about 16974 identical, 132 part gaps, 96 at the depth limit; measured 17034
/// identical, 79 part gaps of the V5 stubs, 89 at the depth limit (every one a `deep-*` case of
/// 159 to 330 levels that Lean parses), 0 unported, different or broken). Step V5 ported the
/// four parts: the 79 rows are identical, the 89 at the depth limit stay.
#[test]
fn only_later_steps_are_missing_av4() {
    let pinned = later::later_av4();
    let expected: BTreeSet<String> = pinned.iter().map(|(id, _, _)| (*id).to_owned()).collect();
    assert_eq!(expected.len(), pinned.len(), "every id once");
    assert_eq!(pinned.len(), AV4_LATER);
    let (missing, wrong) = missing_of("AV4");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let extra: Vec<&String> = missing.difference(&expected).collect();
    let fixed: Vec<&String> = expected.difference(&missing).collect();
    assert!(
        extra.is_empty() && fixed.is_empty(),
        "not identical but not pinned ({}): {extra:?}; pinned but identical ({}): {fixed:?}",
        extra.len(),
        fixed.len()
    );
}

/// The number of pinned cases of AV4 (`later_av4.tsv`).
const AV4_LATER: usize = 89;

/// The same for AV5: exactly the cases of [`later::later_av5`] are not identical, each at the
/// named depth limit of the native guard (expected written 2026-12-08 17:3x in the progress log
/// of w10-v5 before the first replay: none; the deepest case nests 100 containers; measured:
/// 15734 of 15734 identical).
#[test]
fn only_later_steps_are_missing_av5() {
    let pinned = later::later_av5();
    let expected: BTreeSet<String> = pinned.iter().map(|(id, _, _)| (*id).to_owned()).collect();
    assert_eq!(expected.len(), pinned.len(), "every id once");
    assert_eq!(pinned.len(), AV5_LATER);
    let (missing, wrong) = missing_of("AV5");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let extra: Vec<&String> = missing.difference(&expected).collect();
    let fixed: Vec<&String> = expected.difference(&missing).collect();
    assert!(
        extra.is_empty() && fixed.is_empty(),
        "not identical but not pinned ({}): {extra:?}; pinned but identical ({}): {fixed:?}",
        extra.len(),
        fixed.len()
    );
}

/// The number of pinned cases of AV5 (`later_av5.tsv`).
const AV5_LATER: usize = 0;

/// Real Lean on the stored program gives the stored answers (`OXILEAN_LEAN_BIN`, one Lean
/// process per step directory: run with `--test-threads=1`; `LEAN_BACKTRACE=0`, the author's
/// README); skipped with the named message without the variable.
#[test]
fn answers_regenerate() {
    let lean = std::env::var_os(lean_variable(FAMILY));
    let results = regenerate_family(&family_dir(), &answers_of(FAMILY), lean.as_deref())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(results.len(), 8, "the step directories");
    for (step, result) in results {
        match result {
            Regenerated::Skipped(reason) => eprintln!("{FAMILY}/{step}: {reason}"),
            Regenerated::Same {
                r_lines,
                other_lines,
            } => {
                eprintln!("{FAMILY}/{step}: regenerated, {r_lines} R lines, {other_lines} others");
                assert!(
                    ["AV1a", "AV1b", "AV1c", "AV2", "AV3a", "AV3b", "AV4", "AV5"]
                        .contains(&step.as_str())
                );
            }
            Regenerated::Differs(e) => panic!("{FAMILY}/{step}: {e}"),
        }
    }
}

/// A tool of the porter, not a gate: with `OXILEAN_VERSO_DUMP` set, writes the outcome of every
/// case of every step directory to
/// `<temp_dir>/verso-outcomes-<step>.tsv` (id, outcome). Without the variable it does nothing.
#[test]
fn dump_outcomes() {
    if std::env::var_os("OXILEAN_VERSO_DUMP").is_none() {
        return;
    }
    for step in ["AV1a", "AV1b", "AV1c", "AV2", "AV3a", "AV3b", "AV4", "AV5"] {
        let dir = family_dir().join(step);
        let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
        let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
        let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
        let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
        let mut out = String::new();
        for (case, outcome) in &results {
            let o = format!("{outcome:?}").replace(['\n', '\t'], " ");
            out.push_str(&format!("{}\t{}\n", case.id, o));
        }
        let path = std::env::temp_dir().join(format!("verso-outcomes-{step}.tsv"));
        std::fs::write(&path, out).unwrap_or_else(|e| panic!("{e}"));
        // The cases whose engine record of Lean's other output is not empty, one by one.
        let mut printing = String::new();
        for case in &cases {
            let one = std::slice::from_ref(case);
            let quiet = harness::oracle::Answers {
                other: Vec::new(),
                ..answers.clone()
            };
            if harness::oracle::stderr_agrees(one, &quiet, None).is_err() {
                printing.push_str(&format!("{}\n", case.id));
            }
        }
        let path = std::env::temp_dir().join(format!("verso-stderr-{step}.txt"));
        std::fs::write(&path, printing).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// The shapes of the native recursion of the family (decision N3.5): the five block nestings of
/// step V4 (`blocksFn` → `blockFn` → `listItemFn` / `descItemFn` / `blockquoteFn` /
/// `directiveFn` → `blocksFn`, `Lean/DocString/Parser.lean:1681-1930`) and the two role
/// nestings of step V3b (`roleFn` → `inlineFn` / `delimitedInlineFn` → `roleFn`, `:1291-1326`),
/// each nested `n` levels and read by `blocksFn` as a document is.
fn verso_shapes(n: usize) -> Vec<(&'static str, String)> {
    let mut dl = String::new();
    for i in 0..n {
        dl.push_str(&" ".repeat(2 * i));
        dl.push_str(": t\n\n");
    }
    dl.push_str(&" ".repeat(2 * n));
    dl.push_str("a\n");
    let mut directive = String::new();
    for i in 0..n {
        directive.push_str(&":".repeat(3 + n - i));
        directive.push_str("d\n");
    }
    directive.push_str("a\n");
    for i in (0..n).rev() {
        directive.push_str(&":".repeat(3 + n - i));
        directive.push('\n');
    }
    vec![
        ("ul", format!("{}a\n", "- ".repeat(n))),
        ("ol", format!("{}a\n", "1. ".repeat(n))),
        ("quote", format!("{}a\n", "> ".repeat(n))),
        ("dl", dl),
        ("directive", directive),
        ("role", format!("a {}x\n", "{r}".repeat(n))),
        (
            "role-bracketed",
            format!("a {}x{}\n", "{r}[".repeat(n), "]".repeat(n)),
        ),
    ]
}

/// `blocksFn` (with Lean's default block context) on `input`, with the given depth limit and
/// the guard's depth marks recorded.
fn run_blocks(input: &str, max_depth: usize) -> oxilean_syntax::parser::ParserState {
    use oxilean_syntax::engine::core_env::core_engine;
    use oxilean_syntax::native::verso::contexts::BlockCtxt;
    use oxilean_syntax::native::verso::document::blocks_fn;
    use oxilean_syntax::parser::{run_parser_fn, InputContext, ParserModuleContext, ParserState};
    use oxilean_syntax::syntax::BytePos;
    use std::sync::Arc;
    let engine = core_engine().unwrap_or_else(|e| panic!("{e:?}"));
    let mut s = ParserState::new(input, BytePos::new(0));
    s.max_depth = max_depth;
    s.depth_marks = Some(Vec::new());
    run_parser_fn(
        &blocks_fn(&BlockCtxt::default()),
        InputContext::new(input, "<input>"),
        ParserModuleContext::new(Arc::new(engine.env.clone())),
        engine.env.state.token_table(),
        &mut s,
    );
    s
}

/// The stack per level from the depth marks: the lowest address per depth, first to last depth,
/// divided by the levels between them; and the deepest level.
fn per_level(marks: &[(usize, usize)]) -> (usize, usize) {
    let mut lowest: BTreeMap<usize, usize> = BTreeMap::new();
    for &(depth, addr) in marks {
        let e = lowest.entry(depth).or_insert(addr);
        *e = (*e).min(addr);
    }
    let first = lowest.iter().next().map(|(d, a)| (*d, *a));
    let last = lowest.iter().next_back().map(|(d, a)| (*d, *a));
    let bytes = match (first, last) {
        (Some((d0, a0)), Some((d1, a1))) if d1 > d0 => a0.abs_diff(a1) / (d1 - d0),
        _ => 0,
    };
    (bytes, last.map(|(d, _)| d).unwrap_or(0))
}

/// The upper bound of the stack one native level of the family uses in a debug build, measured
/// at the merge of the family (2026-12-08, this machine and toolchain; see
/// [`verso_recursion_stays_inside_a_2mib_stack`]): ul 10,136, ol 9,676, dl 9,708, directive
/// 7,360, quote 5,233, role-bracketed 5,217, role 4,461 bytes per level; 160 levels of the worst
/// (ul) use 1,621,760 of 2,097,152 bytes (77 %, margin 475,392). A compiler change that grows
/// the frame turns the test red by design (report it, do not raise the bound).
///
/// With the feature `instrument-faults` every shape's frame is 16 bytes larger (the planted
/// fault switches are compiled into the functions; first measured in the whole planted-fault
/// suite after the merge, 2026-12-08): ul 10,152, 160 levels = 1,624,320 bytes (77 %). The
/// bound is therefore one figure per build, each the measured one (the orchestrator's decision).
#[cfg(not(feature = "instrument-faults"))]
const MAX_BYTES_PER_VERSO_LEVEL: usize = 10_136;
/// See the bound of the default build above.
#[cfg(feature = "instrument-faults")]
const MAX_BYTES_PER_VERSO_LEVEL: usize = 10_152;

/// **Decision N3.5 for the recursive functions of the family, as amended at the merge of
/// `verso_quot`** (the orchestrator's decision, 2026-12-08): `DEFAULT_MAX_DEPTH` counted levels
/// of the deepest native recursion stay **inside** a 2 MiB stack in a debug build, with the
/// measured bound pinned ([`MAX_BYTES_PER_VERSO_LEVEL`]); no weight per native level and no
/// lower limit for native levels. Each shape of [`verso_shapes`] nests 120 levels on a 256 MiB
/// thread with no limit; then twice the default depth of every shape on a 2 MiB thread ends with
/// the named gap `DepthLimit`, not a crash. Step V4 checked the block shapes against half of
/// 2 MiB in release only (`tests/native/verso/faults_v4.rs`); this is the debug figure.
#[test]
fn verso_recursion_stays_inside_a_2mib_stack() {
    use oxilean_syntax::parser::{EngineGap, DEFAULT_MAX_DEPTH};
    let measured = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            verso_shapes(120)
                .into_iter()
                .map(|(name, input)| {
                    let s = run_blocks(&input, 100_000);
                    let (bytes, depth) = per_level(s.depth_marks.as_deref().unwrap_or(&[]));
                    (name, bytes, depth, s.gap.is_some())
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the measuring thread panicked"));
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let mut worst = 0;
    for (name, bytes, depth, gap) in &measured {
        eprintln!("verso depth ({profile}): {name}: {bytes} bytes per level over {depth} levels");
        assert!(!gap, "{name}: no gap without a limit");
        assert!(*depth >= 100, "{name}: {depth} levels recorded");
        worst = worst.max(*bytes);
    }
    eprintln!(
        "verso depth ({profile}): worst {worst} bytes per level, x {DEFAULT_MAX_DEPTH} = {} bytes of {} (margin {})",
        worst * DEFAULT_MAX_DEPTH,
        2usize << 20,
        (2usize << 20).saturating_sub(worst * DEFAULT_MAX_DEPTH)
    );
    assert!(
        worst <= MAX_BYTES_PER_VERSO_LEVEL,
        "{worst} bytes per level exceed the pinned bound {MAX_BYTES_PER_VERSO_LEVEL}"
    );
    assert!(
        worst * DEFAULT_MAX_DEPTH < 2 << 20,
        "{worst} bytes per level x {DEFAULT_MAX_DEPTH} exceeds 2 MiB"
    );
    let gaps = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            verso_shapes(2 * DEFAULT_MAX_DEPTH)
                .into_iter()
                .map(|(name, input)| (name, run_blocks(&input, DEFAULT_MAX_DEPTH).gap))
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the 2 MiB thread panicked"));
    for (name, gap) in gaps {
        assert!(
            matches!(gap, Some(EngineGap::DepthLimit(_))),
            "{name}: {gap:?}"
        );
    }
}
