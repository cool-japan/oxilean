//! **The replay test of the native family `script`** (gates G-ORC and G-BR of the W10 native
//! design, decision N5.2 point 7; step P1), written after `tests/native_comment.rs`.
//!
//! The fixtures are `tests/fixtures/native/script/AP1/`: the oracle author's `cases.tsv`,
//! `branches.tsv`, `antiquots.tsv` and the generated `cases.lean` verbatim (never edited), and
//! the porter's `cases-port.tsv` when it exists. `script` is a Mathlib family: real Lean's
//! answers (`cases.out`) are corpus side, under `$OXILEAN_NATIVE_ORACLES/script/AP1/`; the
//! cases with `grammar=mathlib` also need `OXILEAN_GRAMMAR_ROOT`. Without the variables the
//! cases are skipped with the harness's named messages, and the test pins that count.
//!
//! The family's planted faults (gate G-ORC, gate G-CACHE-UNIT) are
//! `tests/native_script_faults.rs`.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::steps::{
    answers_of, family_report, lean_variable, regenerate_family, Answers, Regenerated,
    SKIP_NO_NATIVE_ORACLES,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The family.
const FAMILY: &str = "script";

fn family_dir() -> PathBuf {
    common::fixtures_dir().join("native").join(FAMILY)
}

/// The number of cases of the author step AP1 (the author's README and `cases.tsv`).
const AP1_CASES: usize = 528;

/// The cases of AP1 that stop at the engine's named depth gap (`DepthLimit`, 160 category
/// levels): Lean has no such limit. Each nests 160 parentheses (super- or subscript ones) in the
/// inner term run of `scriptParser`, one category level each on top of the inner `termParser`
/// (and, for `sc-deep-term-160`, of the outer `termParser` and Mathlib's `superscriptTerm`).
/// Written before the run (the merge of the family `script`, 2026-12-08, from the inputs; step
/// P1 expected the same set): with the shared edits of the merge made, every other case is
/// identical.
///
/// The shared edits that step P1 asked for and the merge made (before them 99 cases were
/// listed here): the escape `\r` of the case reader (made by the merge of `html`) with the
/// isolated `\r` of a mapping image through `run_nested` (4 cases); the mapping records of
/// Mathlib's layer resolved by the case language (`tests/native/harness/expr.rs`, 53 cases);
/// Lean's default argument of `termParser` (made by the merge of `html`, 36 cases); the
/// environment of the family's program for `grammar=mathlib` cases
/// (`tests/native/harness/menv.rs`, 6 cases and the outer `termParser` cases).
const AP1_DEPTH_LIMIT: &[&str] = &[
    "sc-deep-parens-160",
    "sc-deep-parens-160-sub",
    "sc-deep-parens-160-unclosed",
    "sc-deep-term-160",
];

/// The porter's cases (`cases-port.tsv`, step P1): the empty inner stack (2), the token-cache
/// collision at the end of the input (2), the assertions of `mkMapping` (6).
const AP1_PORT_CASES: usize = 10;

/// The lines Lean prints on standard error for the porter's `mkMapping` cases (one panic line
/// and the indentation line that `assert!` prints after its condition, per case:
/// `sc-port-mkmapping-length`, `-dup-special`, `-dup-normal`, `-dup-second`, `-dup-twice`,
/// `-dup-both`), recorded by the helper `mkMapping` on the case's standard error since the merge
/// of the family (`FnArgs::lean_stderr`), and the two `SyntaxStack.back` panic lines of
/// `sc-port-empty-stack*`, recorded by the port ([`ParserState::stack_back`]).
fn mk_mapping_panic_lines() -> Vec<String> {
    use oxilean_syntax::native::script::{
        MK_MAPPING_PANIC_LENGTH, MK_MAPPING_PANIC_NORMAL, MK_MAPPING_PANIC_SPECIAL,
    };
    [
        MK_MAPPING_PANIC_LENGTH,
        MK_MAPPING_PANIC_SPECIAL,
        MK_MAPPING_PANIC_NORMAL,
        MK_MAPPING_PANIC_SPECIAL,
        MK_MAPPING_PANIC_SPECIAL,
        MK_MAPPING_PANIC_SPECIAL,
    ]
    .iter()
    .flat_map(|text| text.lines().map(str::to_owned))
    .collect()
}

/// The labels of AP1 the author marked unreachable (`branches.tsv`).
const AP1_EXEMPT: &[&str] = &[
    "AI-synthetic-unreachable",
    "ALN-index-panic-unreachable",
    "PP-index-panic-unreachable",
    "SFN-tonormal-panic-unreachable",
];

/// Gates G-ORC and G-BR (labels) for the family. Expected numbers written before the run (the
/// merge of the family `script`, 2026-12-08; step P1's progress log wrote the same before its
/// first run): every case identical but [`AP1_DEPTH_LIMIT`] at the depth gap; real Lean's other
/// lines (the panics of `SyntaxStack.back` and of `mkMapping`) all recorded. The `grammar=mathlib`
/// cases need `OXILEAN_GRAMMAR_ROOT` and `OXILEAN_MODORDER_ROOT`.
#[test]
fn replay_agrees() {
    let answers = answers_of(FAMILY);
    let report = family_report(&family_dir(), &answers);
    let failures = report.failures();
    let ap1 = report.step("AP1").unwrap_or_else(|| panic!("no step AP1"));
    eprintln!(
        "script/AP1: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}, different {:#?}, broken {:#?}",
        ap1.cases,
        ap1.summary.identical,
        ap1.summary.gaps,
        ap1.summary.skipped,
        ap1.summary.unported,
        ap1.labels.labels,
        ap1.labels.exempt,
        ap1.stderr,
        ap1.summary.different,
        ap1.summary.broken
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        report
            .steps
            .iter()
            .map(|s| s.step.as_str())
            .collect::<Vec<_>>(),
        ["AP1"]
    );
    let port_cases = ap1.cases - AP1_CASES;
    eprintln!("script/AP1: {port_cases} porter's cases");
    assert_eq!(port_cases, AP1_PORT_CASES);
    assert_eq!(ap1.labels.labels, 86);
    assert_eq!(ap1.labels.exempt, AP1_EXEMPT);
    match &answers {
        Answers::Skip(reason) => {
            assert_eq!(reason, SKIP_NO_NATIVE_ORACLES);
            let skipped: BTreeMap<String, usize> =
                [(SKIP_NO_NATIVE_ORACLES.to_owned(), ap1.cases)].into();
            assert_eq!(ap1.summary.skipped, skipped);
            assert_eq!(ap1.summary.identical, 0);
        }
        _ => {
            let gaps: BTreeMap<String, (String, Option<String>)> = AP1_DEPTH_LIMIT
                .iter()
                .map(|id| ((*id).to_owned(), ("depth limit".to_owned(), None)))
                .collect();
            assert_eq!(ap1.summary.gaps, gaps);
            assert_eq!(ap1.summary.skipped, BTreeMap::new());
            assert_eq!(ap1.summary.unported, BTreeMap::new());
            assert_eq!(ap1.summary.different, Vec::<String>::new());
            assert_eq!(ap1.summary.broken, Vec::<String>::new());
            assert_eq!(ap1.summary.identical, ap1.cases - AP1_DEPTH_LIMIT.len());
            // 2 `SyntaxStack.back` lines + 6 x 2 `mkMapping` lines.
            assert_eq!(mk_mapping_panic_lines().len(), 12);
            assert_eq!(ap1.stderr, Some(Ok(2 + mk_mapping_panic_lines().len())));
            assert_eq!(
                (&report.antiquots.agreed, &report.antiquots.pending),
                (
                    &vec!["Mathlib.Tactic.Superscript.scriptParser".to_owned()],
                    &Vec::new()
                )
            );
        }
    }
}

/// Real Lean with Mathlib on the stored programs gives the stored answers
/// (`OXILEAN_MATHLIB_LEAN`; run with `--test-threads=1`); skipped with the named message
/// without the variable.
#[test]
fn answers_regenerate() {
    let lean = std::env::var_os(lean_variable(FAMILY));
    let results = regenerate_family(&family_dir(), &answers_of(FAMILY), lean.as_deref())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(results.len(), 1, "the step directories");
    for (step, result) in results {
        match result {
            Regenerated::Skipped(reason) => eprintln!("{FAMILY}/{step}: {reason}"),
            Regenerated::Same {
                r_lines,
                other_lines,
            } => {
                eprintln!("{FAMILY}/{step}: regenerated, {r_lines} R lines, {other_lines} others");
            }
            Regenerated::Differs(e) => panic!("{FAMILY}/{step}: {e}"),
        }
    }
}
