//! Tests of a term error that keeps its declaration (Lean's `exceptionToSorry`) and of the
//! range of a term error inside a tactic, mirroring real Lean 4.37 on the files kept in the
//! corpus at `handover/tui-2j-work/leancheck/` (`j1_body.lean`, `j2b_type.lean`,
//! `j3b_binder.lean`, `j4_tactic.lean`, Lean's output in `*.out`). The sources are copied here
//! (without the `#check` / `#print` lines, which only show Lean's result), so positions are
//! given as Lean prints them: 1-based line, 0-based character column.
//!
//! The expectations, each by name:
//! - `body-kept`: a failing body is one error at the term; the definition is added with a
//!   synthetic sorry (admitted for `elab_error`), with no "declaration uses `sorry`" warning,
//!   and a later command uses it;
//! - `type-kept`: a definition whose type (or a binder type) failed is added (`g : sorry`);
//! - `theorem-dropped`: a theorem whose type failed is not added (Lean's kernel does not have
//!   it either), and its `by` blocks are not run;
//! - `term-range`: an error of a term inside a tactic is reported at the term (the argument of
//!   `exact` / `apply`, the value of `have`, a rule of `rw`);
//! - `still-failed`: every such file still fails a command that promises verification;
//! - `legacy`: the legacy pipelines are unchanged (the failed declaration is not added).
//!
//! - `every-error`: the tactic file has exactly Lean's errors (also "unsolved goals" at the `by`
//!   of a `rw` stopped by its failed rule);
//! - `uses-sorry`: a later declaration using one whose binder type failed warns "declaration
//!   uses `sorry`", as in Lean.
//!
//! Planted faults: [`TraceFault::FailedDeclNotAdded`] breaks `body-kept`,
//! [`TraceFault::TermErrorAtStepRange`] breaks `term-range`,
//! [`TraceFault::AbortWithoutUnsolvedGoals`] breaks `every-error`.

use super::{elaborate_source, environment, DeclStatus, EnvSetup, FileElab, FrontendOptions};
use super::{LegacyPipeline, Severity};
use crate::tactic::trace::{with_fault, TraceFault};
use oxilean_kernel::{Environment, Name};

const BODY: &str = "def f : Nat := fooBar\ntheorem uses_f : f = f := rfl\n";
// The unknown names are dotted (`Foo.Typ`): Lean's `j2b_type.lean` / `j3b_binder.lean` set
// `autoImplicit false`, which the present parser does not read (a top-level `set_option` is a
// parser gap); with Lean's default an atomic unknown name of a header (`FooType`) is an
// auto-bound implicit argument, the named outcome "unsupported" in OxiLean. A dotted name is
// never auto-bound, so Lean reports it, at the same positions, whatever the option says.
const TYPE: &str = "def g : Foo.Typ := 1\n\ntheorem t_bad_type : Foo.Prp := by\n  trivial\n\ntheorem uses_t : True := by\n  have := t_bad_type\n  trivial\n";
const BINDER: &str = "def h (x : Bar.Typ) : Nat := 0\ntheorem uses_h : h = h := rfl\n";
const TACTIC: &str = "theorem t1 (p : Prop) (hp : p) : p := by\n  exact fooHyp\n\ntheorem t2 (p q : Prop) (hp : p) : p ∧ q := by\n  constructor\n  · exact hp\n  · apply bazLemma\ntheorem t3 (p : Prop) (hp : p) : p := by\n  have h : p := quxTerm\n  exact h\ntheorem t4 (a b : Nat) (h : a = b) : b = a := by\n  rw [noSuchLemma]\n";

fn run(src: &str) -> (FileElab, Environment) {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let file = elaborate_source(src, &mut env, &FrontendOptions::default());
    (file, env)
}

fn status(file: &FileElab, name: &str) -> Option<DeclStatus> {
    file.decls
        .iter()
        .find(|d| d.name.as_deref() == Some(name))
        .map(|d| d.status)
}

/// The (line, column) of byte `b` of `src`, as Lean prints positions.
fn lean_pos(src: &str, b: usize) -> (usize, usize) {
    let before = &src[..b];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count());
    (line, col)
}

/// The error positions of `file`, as Lean prints them.
fn error_positions(src: &str, file: &FileElab) -> Vec<(usize, usize)> {
    file.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| lean_pos(src, d.bytes.start))
        .collect()
}

fn elab_error(s: Option<DeclStatus>) -> bool {
    matches!(s, Some(DeclStatus::Admitted(r)) if r.elab_error)
}

fn body_violations() -> Vec<String> {
    let mut out = Vec::new();
    let (file, env) = run(BODY);
    // Lean: `j1_body.lean:1:15: error: Unknown identifier `fooBar``, nothing else.
    if error_positions(BODY, &file) != vec![(1, 15)] {
        out.push(format!(
            "body-kept: errors {:?}",
            error_positions(BODY, &file)
        ));
    }
    if !elab_error(status(&file, "f")) {
        out.push(format!("body-kept: f is {:?}", status(&file, "f")));
    }
    if env.find(&Name::str("f")).is_none() {
        out.push("body-kept: f was not added".to_string());
    }
    if file
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Warning)
    {
        out.push("body-kept: a warning".to_string());
    }
    if status(&file, "uses_f") != Some(DeclStatus::Checked) {
        out.push(format!(
            "body-kept: uses_f is {:?}",
            status(&file, "uses_f")
        ));
    }
    if file.first_blocker().is_none() {
        out.push("still-failed: the file passes".to_string());
    }
    out
}

#[test]
fn a_failing_body_keeps_the_definition() {
    let v = body_violations();
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn fault_failed_declaration_not_added_is_caught() {
    let v = with_fault(TraceFault::FailedDeclNotAdded, body_violations);
    assert!(v.iter().any(|x| x == "body-kept: f was not added"), "{v:?}");
}

#[test]
fn a_failing_type_keeps_a_definition_and_drops_a_theorem() {
    let (file, env) = run(TYPE);
    let errors = error_positions(TYPE, &file);
    // Lean: errors at 2:8 (`FooType`... here line 1) and at `FooProp` (`Foo.Prp` here); Lean then runs the
    // proof on `⊢ sorry` (an `assumption` error at its `trivial`), which OxiLean does not.
    assert!(errors.contains(&(1, 8)), "{errors:?}");
    assert!(errors.contains(&(3, 21)), "{errors:?}");
    assert!(elab_error(status(&file, "g")), "{:?}", status(&file, "g"));
    assert!(env.find(&Name::str("g")).is_some(), "g was not added");
    // theorem-dropped
    assert_eq!(status(&file, "t_bad_type"), Some(DeclStatus::ElabError));
    assert!(env.find(&Name::str("t_bad_type")).is_none());
    let traced = file
        .decls
        .iter()
        .find(|d| d.name.as_deref() == Some("t_bad_type"))
        .and_then(|d| d.trace.as_ref())
        .is_some_and(|t| !t.steps.is_empty());
    assert!(
        !traced,
        "the proof of t_bad_type ran on a goal OxiLean cannot state"
    );
    // A later use fails (Lean: the kernel does not know it).
    assert!(!matches!(
        status(&file, "uses_t"),
        Some(DeclStatus::Checked)
    ));
    assert!(file.first_blocker().is_some());
}

#[test]
fn a_failing_binder_type_keeps_the_definition() {
    let (file, env) = run(BINDER);
    assert_eq!(error_positions(BINDER, &file), vec![(1, 11)]);
    assert!(elab_error(status(&file, "h")), "{:?}", status(&file, "h"));
    assert!(env.find(&Name::str("h")).is_some());
    // Lean (`j3b_binder.out`): the later `theorem uses_h : h = h := rfl` warns
    // "declaration uses `sorry`" at 5:8 (its name; line 2 here).
    let warnings: Vec<(usize, usize, String)> = file
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .map(|d| {
            let (l, c) = lean_pos(BINDER, d.bytes.start);
            (l, c, d.message.clone())
        })
        .collect();
    let expected = vec![(2, 8, "declaration uses `sorry`".to_string())];
    assert_eq!(warnings, expected);
    assert!(
        matches!(status(&file, "uses_h"), Some(DeclStatus::Admitted(r)) if r.user_sorry && !r.elab_error),
        "{:?}",
        status(&file, "uses_h")
    );
}

fn term_range_violations() -> Vec<String> {
    let (file, _) = run(TACTIC);
    let errors = error_positions(TACTIC, &file);
    // Lean: 2:8 `fooHyp`, 7:10 `bazLemma`, 9:16 `quxTerm`, 12:6 `noSuchLemma`.
    [(2, 8), (7, 10), (9, 16), (12, 6)]
        .iter()
        .filter(|p| !errors.contains(p))
        .map(|p| format!("term-range: no error at {p:?}, errors {errors:?}"))
        .collect()
}

/// `every-error`: the errors of the tactic file are Lean's, each by position and kind
/// (`j4_tactic.out`): the four unknown names, and "unsolved goals" at the `by` of `t4`, whose
/// `rw` stopped at its failed rule (Lean's `throwAbortTactic`).
fn tactic_error_violations() -> Vec<String> {
    let (file, _) = run(TACTIC);
    let mut all: Vec<(usize, usize, bool)> = file
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| {
            let (l, c) = lean_pos(TACTIC, d.bytes.start);
            (l, c, d.message.starts_with("unsolved goals"))
        })
        .collect();
    all.sort();
    let lean = vec![
        (2, 8, false),
        (7, 10, false),
        (9, 16, false),
        (11, 46, true),
        (12, 6, false),
    ];
    if all == lean {
        Vec::new()
    } else {
        vec![format!("every-error: {all:?}, Lean {lean:?}")]
    }
}

#[test]
fn every_error_of_the_tactic_file_is_lean_s() {
    let v = tactic_error_violations();
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn fault_abort_without_unsolved_goals_is_caught() {
    let v = with_fault(
        TraceFault::AbortWithoutUnsolvedGoals,
        tactic_error_violations,
    );
    assert!(
        !v.is_empty(),
        "a rw stopped by its rule left no unsolved goals and went unnoticed"
    );
}

#[test]
fn a_term_error_in_a_tactic_is_reported_at_the_term() {
    let v = term_range_violations();
    assert!(v.is_empty(), "{v:?}");
}

#[test]
fn fault_term_error_at_step_range_is_caught() {
    let v = with_fault(TraceFault::TermErrorAtStepRange, term_range_violations);
    assert!(
        !v.is_empty(),
        "a term error at the step's range went unnoticed"
    );
}

#[test]
fn the_legacy_pipelines_do_not_keep_a_failed_declaration() {
    for pipeline in [
        LegacyPipeline::Cli,
        LegacyPipeline::BuildStep,
        LegacyPipeline::Lsp,
        LegacyPipeline::Oxilake,
        LegacyPipeline::Wasm,
    ] {
        let (mut env, _) = environment(EnvSetup::Prelude);
        let file = elaborate_source(BODY, &mut env, &FrontendOptions::legacy(pipeline));
        assert_eq!(
            status(&file, "f"),
            Some(DeclStatus::ElabError),
            "{pipeline:?}"
        );
        assert!(env.find(&Name::str("f")).is_none(), "{pipeline:?}");
    }
}
