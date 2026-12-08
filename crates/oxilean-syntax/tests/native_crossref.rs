//! **The replay test of the native family `crossref`, steps X1 and X2** (the six cross-reference
//! identifiers of `Mathlib/Tactic/CrossRefAttribute.lean:186-398`; gates G-ORC and G-BR of the
//! W10 native design). Written after `tests/native_comment.rs`, the worked example.
//!
//! The fixtures are `tests/fixtures/native/crossref/AX1/`: the oracle author's `cases.tsv`,
//! `branches.tsv`, `antiquots.tsv`, the generated program `cases.lean` and real Lean's answers
//! `cases.out` (Mathlib family: the replay reads the answers from
//! `$OXILEAN_NATIVE_ORACLES/crossref/AX1/cases.out`; the copy beside the cases is the author's
//! file, checked byte for byte with the corpus-side one in `corpus_answers_are_the_stored_ones`).
//! Cases with `grammar=mathlib` (the wrapper defs `Mathlib.CrossRef.<x>Parser`) also need
//! `OXILEAN_GRAMMAR_ROOT`.
//!
//! Three runs are pinned, each from the author's counts (`README.md` of AX1: 4,377 cases, 106
//! labels, `antiquots.tsv` empty) and `cases.tsv` (300 cases carry the flag `grammar=mathlib`),
//! written before the first run (2026-12-08, progress log of w10-x1):
//!
//! * without `OXILEAN_NATIVE_ORACLES`: all 4,377 cases skipped under the named message;
//! * with it, without the grammar root: 300 skipped under the grammar message, 4,077 identical;
//! * with both: 4,377 identical, no gap, nothing unported.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use engine::oracle::state_line;
use harness::cases::{read_dir, OUT_FILE};
use harness::expr::eval_text;
use harness::oracle::{
    core_tokens, input_context, mathlib_compiler, module_context, parse_answers, with_ctx,
    SKIP_NO_GRAMMAR_ROOT,
};
use harness::steps::{
    answers_of, family_report, lean_variable, regenerate_family, Regenerated, ENV_NATIVE_ORACLES,
    SKIP_NO_NATIVE_ORACLES,
};
use oxilean_syntax::parser::{run_parser_fn, ParserState};
use oxilean_syntax::syntax::BytePos;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The family.
const FAMILY: &str = "crossref";

/// One step of the family: its name, cases, cases that carry `grammar=mathlib`, labels of
/// `branches.tsv`, exempt labels (unreachable, by name), and whether `antiquots.tsv` has a row.
struct StepPins {
    step: &'static str,
    cases: usize,
    wrapper_cases: usize,
    labels: usize,
    exempt: &'static [&'static str],
    /// The cases that stop at the engine's depth limit (a named gap, `depth limit`): the author's
    /// `aqt-deep-*` cases from 160 levels of `$(...)` on (the engine's `DEFAULT_MAX_DEPTH` is 160).
    depth_gaps: &'static [&'static str],
}

/// AX2's cases that reach the engine's depth limit when it is 160 (measured: the first run of the
/// replay; the expectation written before it was `no gaps`, and the orchestrator's decision says a
/// guard shows as a named gap): the deep `$(((...x...)))` cases of 160 levels and more.
const DEEP_CASES: &[&str] = &[
    "aqt-deep-parens-160",
    "aqt-deep-parens-161",
    "aqt-deep-parens-200",
    "aqt-deep-parens-320",
    "aqt-deep-parens-321",
    "aqt-deep-parens-400",
    "aqt-deep-parens-unclosed-161",
];

/// The pins, from the authors' README files and `cases.tsv` (AX1: 4,377 cases, 300 of them
/// `grammar=mathlib`, 106 labels; AX2: 900 cases, 141 `grammar=mathlib`, 54 labels, 5 of them
/// `-unreachable`), written before the first run.
const STEPS: [StepPins; 2] = [
    StepPins {
        step: "AX1",
        cases: 4377,
        wrapper_cases: 300,
        labels: 106,
        exempt: &[],
        depth_gaps: &[],
    },
    StepPins {
        step: "AX2",
        cases: 900,
        wrapper_cases: 141,
        labels: 54,
        exempt: &[
            "OE-merge-moved-unreachable",
            "OE-merge-noerror-unreachable",
            "OE-moved-error-unreachable",
            "OE-ok-return-unreachable",
            "OE-q-ok-unreachable",
        ],
        depth_gaps: DEEP_CASES,
    },
];

fn family_dir() -> PathBuf {
    common::fixtures_dir().join("native").join(FAMILY)
}

fn grammar_root_set() -> bool {
    std::env::var_os("OXILEAN_GRAMMAR_ROOT").is_some()
}

/// Gates G-ORC and G-BR (labels) for the family, in the run the environment gives; gate G-AQ's
/// author/registry agreement on `antiquots.tsv` (AX2's one row is jsxText's).
#[test]
fn replay_agrees() {
    let report = family_report(&family_dir(), &answers_of(FAMILY));
    let failures = report.failures();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        report
            .steps
            .iter()
            .map(|s| s.step.as_str())
            .collect::<Vec<_>>(),
        ["AX1", "AX2"]
    );
    for pins in &STEPS {
        let st = report
            .step(pins.step)
            .unwrap_or_else(|| panic!("no step {}", pins.step));
        eprintln!(
            "crossref/{}: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
             exempt {:?}, other lines {:?}",
            pins.step,
            st.cases,
            st.summary.identical,
            st.gap_counts(),
            st.summary.skipped,
            st.summary.unported,
            st.labels.labels,
            st.labels.exempt,
            st.stderr
        );
        assert_eq!(st.cases, pins.cases, "{}", pins.step);
        let gaps: Vec<&str> = st.summary.gaps.keys().map(String::as_str).collect();
        let want_gaps = if std::env::var_os(ENV_NATIVE_ORACLES).is_some() && grammar_root_set() {
            pins.depth_gaps.to_vec()
        } else {
            Vec::new()
        };
        assert_eq!(gaps, want_gaps, "{}", pins.step);
        assert!(
            st.summary
                .gaps
                .values()
                .all(|g| *g == ("depth limit".to_owned(), None)),
            "{}: every gap is the depth limit",
            pins.step
        );
        assert_eq!(st.summary.unported, BTreeMap::new(), "{}", pins.step);
        assert_eq!(st.labels.labels, pins.labels, "{}", pins.step);
        assert_eq!(st.labels.exempt, pins.exempt, "{}", pins.step);
        let mut skipped = BTreeMap::new();
        if std::env::var_os(ENV_NATIVE_ORACLES).is_none() {
            skipped.insert(SKIP_NO_NATIVE_ORACLES.to_owned(), pins.cases);
        } else if !grammar_root_set() {
            skipped.insert(SKIP_NO_GRAMMAR_ROOT.to_owned(), pins.wrapper_cases);
        }
        assert_eq!(st.summary.skipped, skipped, "{}", pins.step);
        let skipped_cases: usize = skipped.values().sum();
        assert_eq!(
            st.summary.identical,
            pins.cases - skipped_cases - want_gaps_len(&st.summary.gaps),
            "{}",
            pins.step
        );
    }
    // The registry's one `AntiquotUse` of the family is jsxText's; AX2's `antiquots.tsv` has
    // exactly that row (AX1's is empty), so the use is agreed field by field and nothing is
    // pending.
    assert_eq!(
        report.antiquots.agreed,
        ["ProofWidgets.Jsx.jsxText".to_owned()]
    );
    assert_eq!(report.antiquots.pending, Vec::<String>::new());
    let declared: Vec<&str> = oxilean_syntax::native::registry::natives()
        .filter(|(family, def)| *family == FAMILY && !def.antiquots.is_empty())
        .map(|(_, def)| def.spec.name)
        .collect();
    assert_eq!(
        declared,
        ["ProofWidgets.Jsx.jsxText"],
        "AntiquotUse of the family"
    );
}

/// The stored answers beside the cases are the corpus-side file the replay reads (author's file
/// as regenerated by the orchestrator); skipped without the variable.
#[test]
fn corpus_answers_are_the_stored_ones() {
    let Some(root) = std::env::var_os(ENV_NATIVE_ORACLES) else {
        eprintln!("{SKIP_NO_NATIVE_ORACLES}");
        return;
    };
    for pins in &STEPS {
        let corpus = PathBuf::from(&root)
            .join(FAMILY)
            .join(pins.step)
            .join("cases.out");
        let stored = family_dir().join(pins.step).join("cases.out");
        let a = std::fs::read(&corpus).unwrap_or_else(|e| panic!("{}: {e}", corpus.display()));
        let b = std::fs::read(&stored).unwrap_or_else(|e| panic!("{}: {e}", stored.display()));
        assert!(
            a == b,
            "{}: the corpus-side cases.out differs from the stored copy",
            pins.step
        );
    }
}

/// Real Lean with Mathlib on the stored program gives the stored answers (`OXILEAN_MATHLIB_LEAN`,
/// one Lean process; run with `--test-threads=1`); skipped with the named message without the
/// variable.
#[test]
fn answers_regenerate() {
    let lean = std::env::var_os(lean_variable(FAMILY));
    let results = regenerate_family(&family_dir(), &answers_of(FAMILY), lean.as_deref())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(results.len(), STEPS.len(), "the step directories");
    for (step, result) in results {
        match result {
            Regenerated::Skipped(reason) => eprintln!("{FAMILY}/{step}: {reason}"),
            Regenerated::Same {
                r_lines,
                other_lines,
            } => {
                eprintln!("{FAMILY}/{step}: regenerated, {r_lines} R lines, {other_lines} others");
                let pins = STEPS
                    .iter()
                    .find(|p| p.step == step)
                    .unwrap_or_else(|| panic!("unknown step {step}"));
                assert_eq!((r_lines, other_lines), (pins.cases, 1), "{step}");
            }
            Regenerated::Differs(e) => panic!("{FAMILY}/{step}: {e}"),
        }
    }
}

fn want_gaps_len<T>(gaps: &BTreeMap<String, T>) -> usize {
    gaps.len()
}

/// The deep cases are not a defect of the port: with the depth limit raised (on a thread with a
/// big stack, the way `tests/engine_depth.rs` measures) each of them gives real Lean's line.
/// Needs both variables; skipped with the named messages otherwise.
#[test]
fn deep_cases_agree_with_a_raised_depth_limit() {
    if std::env::var_os(ENV_NATIVE_ORACLES).is_none() {
        eprintln!("{SKIP_NO_NATIVE_ORACLES}");
        return;
    }
    if !grammar_root_set() {
        eprintln!("{SKIP_NO_GRAMMAR_ROOT}");
        return;
    }
    let handle = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(deep_cases_body)
        .unwrap_or_else(|e| panic!("thread: {e}"));
    handle
        .join()
        .unwrap_or_else(|_| panic!("deep cases panicked"));
}

fn deep_cases_body() {
    let dir = family_dir().join("AX2");
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let root = std::env::var_os(ENV_NATIVE_ORACLES).unwrap_or_else(|| panic!("no root"));
    let text = std::fs::read_to_string(PathBuf::from(root).join(FAMILY).join("AX2").join(OUT_FILE))
        .unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    let tokens = core_tokens();
    for id in DEEP_CASES {
        let case = cases
            .iter()
            .find(|c| c.id == *id)
            .unwrap_or_else(|| panic!("no case {id}"));
        let compiler = mathlib_compiler().unwrap_or_else(|| panic!("no mathlib compiler"));
        let value = eval_text(compiler, &case.expr).unwrap_or_else(|e| panic!("{id}: {e}"));
        let parser = value.into_parser().unwrap_or_else(|e| panic!("{id}: {e}"));
        let f = with_ctx(&case.ctx, parser.func);
        let mut s = ParserState::new(&case.input, BytePos::new(case.start));
        s.max_depth = 2000;
        run_parser_fn(
            &f,
            input_context(case),
            module_context(&case.ctx),
            tokens.clone(),
            &mut s,
        );
        assert_eq!(s.gap, None, "{id}");
        let want = answers
            .lines
            .get(*id)
            .unwrap_or_else(|| panic!("no line {id}"));
        assert_eq!(&state_line(id, &s), want, "{id}");
    }
}
