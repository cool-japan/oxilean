//! The term oracle gate: the term, binder and reference information OxiLean records
//! (`FrontendOptions::term_info`, `oxilean_elab::info_tree::terms`) against the records real
//! Lean wrote for the same fixtures (`tests/fixtures/steps/<name>.terms.jsonl`, written by
//! `tools/infoview-oracle/Recorder.lean`; `tools/infoview-oracle/regen.sh --check` rechecks them
//! with real Lean).
//!
//! What is compared, per fixture:
//! - binders: name, byte range, pattern variable or not (the declared names: range);
//! - the locals in scope at every written term Lean records (by range);
//! - references to locals and to constants of the same file: name, range, definition range.
//!
//! Every oracle element gets one outcome (see `term_oracle/compare.rs`); the outcomes are
//! pinned per fixture and per cause in `term_oracle/pins.tsv`. Elements of a supported
//! construct must match: no outcome `mismatch` or `missing`, no `extra` element.

#[path = "term_oracle/compare.rs"]
mod compare;
mod data_gate;
#[path = "term_oracle/model.rs"]
mod model;

use compare::{compare, report_text, Report};
use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use oxilean_elab::tactic::trace::{with_fault, TraceFault};

fn elaborate(src: &str) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let mut opts = FrontendOptions::default();
    opts.term_info = true;
    elaborate_source(src, &mut env, &opts)
}

fn run_all() -> Report {
    let mut report = Report::default();
    for name in model::fixture_names() {
        let lean = model::lean_records(&name);
        let file = elaborate(&model::source(&name));
        let ox = model::oxilean_records(&file);
        compare(&name, &lean, &ox, &file, &mut report);
    }
    report
}

/// The pinned outcomes.
fn pins() -> String {
    let path = model::fixtures_dir()
        .parent()
        .map(|p| p.join("../term_oracle/pins.tsv"))
        .unwrap_or_default();
    std::fs::read_to_string(&path).unwrap_or_default()
}

/// Outcomes that may never be pinned: a supported element that differs, is missing or is extra.
fn is_failure(outcome: &str) -> bool {
    outcome.starts_with("mismatch")
        || outcome.starts_with("missing")
        || outcome.starts_with("extra")
}

fn failures(report: &Report) -> Vec<String> {
    report
        .iter()
        .filter(|((_, _, outcome), _)| is_failure(outcome))
        .map(|((f, w, o), n)| format!("{f} {w} x{n}: {o}"))
        .collect()
}

#[test]
fn print_report() {
    if crate::data_gate::absent() {
        return;
    }
    let report = run_all();
    let text = report_text(&report);
    let out = std::env::temp_dir().join("oxilean-term-oracle-report.tsv");
    let _ = std::fs::write(&out, &text);
    println!("{text}");
}

#[test]
fn term_records_match_oracle() {
    if crate::data_gate::absent() {
        return;
    }
    let report = run_all();
    let fails = failures(&report);
    assert!(
        fails.is_empty(),
        "elements that differ from real Lean:\n{}",
        fails.join("\n")
    );
    let text = report_text(&report);
    assert_eq!(
        text,
        pins(),
        "the outcomes moved: update term_oracle/pins.tsv after checking"
    );
}

#[test]
fn planted_fault_scope_not_closed_is_caught() {
    let report = with_fault(TraceFault::TermScopeNotClosed, run_all);
    assert!(
        failures(&report).iter().any(|f| f.contains(" scope ")),
        "a binder scope left open must make locals leak into later terms"
    );
}

#[test]
fn planted_fault_pattern_whole_range_is_caught() {
    let report = with_fault(TraceFault::TermPatternWholeRange, run_all);
    assert!(
        failures(&report).iter().any(|f| f.contains("binder")),
        "a pattern variable at its whole pattern's range must not match"
    );
}

#[test]
fn planted_fault_ref_shadowed_is_caught() {
    let report = with_fault(TraceFault::TermRefShadowed, run_all);
    assert!(
        failures(&report).iter().any(|f| f.contains(" ref ")),
        "a reference resolved to the shadowed local must not match"
    );
}

#[test]
#[ignore = "a debugging aid: prints the info tree of the fixture named by TERM_ORACLE_DUMP"]
fn dump_tree() {
    if crate::data_gate::absent() {
        return;
    }
    let Ok(name) = std::env::var("TERM_ORACLE_DUMP") else {
        return;
    };
    let file = elaborate(&model::source(&name));
    for t in &file.info_trees {
        println!("{}", oxilean_elab::info_tree::serialize_info_tree(t));
    }
}

/// The stated difference `pp.proofs`: a `⋯` of Lean stands for one argument of OxiLean's
/// printing (an atom or a parenthesized term), and nothing else differs.
#[test]
fn an_elided_proof_is_a_stated_printer_difference() {
    use compare::elides_proofs_of;
    assert!(elides_proofs_of("Z ⋯", "Z (h 0)"));
    assert!(elides_proofs_of("Z ⋯", "Z hp"));
    assert!(elides_proofs_of("R ⋯ ⋯", "R (f (g a)) b"));
    assert!(!elides_proofs_of("Z ⋯", "Y (h 0)"));
    assert!(!elides_proofs_of("Z ⋯", "Z (h 0) x"));
    assert!(!elides_proofs_of("Z a", "Z b"));
    assert!(!elides_proofs_of("Z ⋯", "Z"));
}
