//! Tests of admitted proofs in the frontend, mirroring real Lean 4.37 on the files kept in the
//! corpus at `handover/tui-1d-work/leancheck/` (`form.lean`, `usable.lean`, `warnings.lean`,
//! with Lean's output in `*.out` and `*.json.out`). The sources are copied here verbatim, so
//! Lean's positions apply: messages are (severity, line, column, end line, end column) with
//! 1-based lines and 0-based character columns, as `lean --json` prints them.
//!
//! The planted faults of the admitted gates ([`TraceFault::AdmittedNotAdded`],
//! [`TraceFault::UnverifiedAsChecked`], [`TraceFault::UserSorryAsUnverified`]) each turn a named
//! expectation below red.

use super::{elaborate_source, environment, DeclStatus, DiagnosticCause, EnvSetup, FileElab};
use super::{CheckBlocker, FrontendOptions, Severity};
use crate::admit::{sorries_in, AdmitReason, AdmitReasons, SorryLabel};
use crate::tactic::trace::{with_fault, TraceFault};
use oxilean_kernel::{Environment, Expr, Level, Name};

const FORM: &str = "-- The form of the sorry term (user sorry, tactic sorry, synthetic sorry of a failed proof and of unsolved goals).
set_option pp.all true

theorem user_term (p : Prop) : p := sorry
#print user_term
#print axioms user_term

theorem user_tactic (p : Prop) : p := by
  sorry
#print user_tactic

theorem failed (p q : Prop) (hp : p) : q := by
  exact hp
#print failed
#print axioms failed

theorem unsolved (p q : Prop) (hp : p) : p ∧ q := by
  constructor
  exact hp
#print unsolved

theorem ok (p : Prop) (hp : p) : p := by
  exact hp
#print axioms ok
";

const USABLE: &str =
    "-- A proof that failed (a failing step, unsolved goals) is still added; later commands use it.
theorem failed_step (p q : Prop) (hp : p) : q := by
  exact hp

theorem uses_failed_step (p q : Prop) (hp : p) : q := failed_step p q hp

theorem unsolved (p q : Prop) (hp : p) : p ∧ q := by
  constructor
  exact hp

theorem uses_unsolved (p q : Prop) (hp : p) : q := (unsolved p q hp).right

theorem user_sorry (p : Prop) : p := by
  sorry

theorem uses_user_sorry (p : Prop) : p := user_sorry p

#print axioms uses_failed_step
#print axioms uses_unsolved
#print axioms uses_user_sorry
";

const WARNINGS: &str = "-- Where Lean warns `declaration uses sorry`, and where it does not.
theorem term_sorry (p : Prop) : p := sorry

theorem tactic_sorry (p : Prop) : p := by
  sorry

theorem bullet_sorry (p q : Prop) (hp : p) : p ∧ q := by
  constructor
  · exact hp
  · sorry

theorem tactic_admit (p : Prop) : p := by
  admit

example (p : Prop) : p := sorry

theorem sorry_and_error (p q : Prop) (hp : p) : p ∧ q := by
  constructor
  · exact hq
  · sorry

theorem exact_sorry (p : Prop) : p := by
  exact sorry

theorem two_sorries (p q : Prop) : p ∧ q := ⟨sorry, sorry⟩

theorem uses_sorried (p : Prop) : p := term_sorry p

def sorry_def : Nat := sorry

private theorem priv_sorry (p : Prop) : p := sorry

namespace Foo
theorem ns_sorry (p : Prop) : p := sorry
end Foo

@[simp] theorem attr_sorry (p : Prop) : p := sorry
";

type Msg = (&'static str, usize, usize, usize, usize);

fn run_in(env: &mut Environment, src: &str) -> FileElab {
    elaborate_source(src, env, &FrontendOptions::default())
}

fn run(src: &str) -> (Environment, FileElab) {
    let (mut env, failures) = environment(EnvSetup::Prelude);
    assert!(failures.is_empty(), "{failures:?}");
    let file = run_in(&mut env, src);
    (env, file)
}

fn severity(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Information => "information",
    }
}

/// The diagnostics of `file` in Lean's units, with the stage that raised each.
fn messages(file: &FileElab) -> Vec<(Msg, &'static str)> {
    file.diagnostics
        .iter()
        .map(|d| {
            let (sl, sc) = file.positions.byte_to_lean_position(d.bytes.start);
            let (el, ec) = file.positions.byte_to_lean_position(d.bytes.end);
            ((severity(d.severity), sl, sc, el, ec), d.cause.stage())
        })
        .collect()
}

fn decl<'a>(file: &'a FileElab, name: &str) -> &'a super::DeclElab {
    file.decls
        .iter()
        .find(|d| d.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name} is not a command of the file"))
}

fn reasons(user_sorry: bool, proof_failed: bool, without_term: bool) -> DeclStatus {
    DeclStatus::Admitted(AdmitReasons {
        user_sorry,
        proof_failed,
        without_term,
        ..AdmitReasons::default()
    })
}

/// The one sorry of the value of `name` in `env`.
fn only_sorry(env: &Environment, name: &str) -> crate::admit::SorryView {
    let info = env
        .find(&Name::str(name))
        .unwrap_or_else(|| panic!("{name} was not added"));
    let value = info
        .value()
        .unwrap_or_else(|| panic!("{name} has no value"));
    let found = sorries_in(value);
    assert_eq!(found.len(), 1, "{name}: {value:?}");
    found[0].clone()
}

fn label(start: (u64, u64), end: (u64, u64)) -> SorryLabel {
    SorryLabel {
        module: None,
        start,
        end,
        start_utf16: start.1,
        end_utf16: end.1,
    }
}

/// `form.lean`: the term, the flag and the label of every sorry are Lean's (Lean's tags read
/// `form.4.36.4.41.36.41._sorry…`, `form.9.2.9.7.2.7…`, `form.12.44.13.10.44.10…` and
/// `form.17.50.19.10.50.10…`; this file is elaborated without a module name).
#[test]
fn sorry_terms_have_lean_s_form() {
    let (env, file) = run(FORM);
    let user = only_sorry(&env, "user_term");
    assert!(!user.synthetic);
    assert_eq!(user.label, Some(label((4, 36), (4, 41))));
    // `sorryAx.{0} (∀ (tag : Lean.Name), p) Bool.false <tag>`.
    match &user.ty {
        Expr::Pi(_, n, dom, _) => {
            assert_eq!(n.to_string(), "tag");
            assert_eq!(**dom, Expr::Const(Name::str("Lean.Name"), vec![]));
        }
        other => panic!("the sorry's type is {other:?}"),
    }
    let value = env
        .find(&Name::str("user_term"))
        .and_then(|i| i.value().cloned())
        .unwrap_or_else(|| panic!("no value"));
    let head = |e: &Expr| -> Option<Expr> {
        let mut cur = e;
        while let Expr::Lam(_, _, _, b) = cur {
            cur = b;
        }
        while let Expr::App(f, _) = cur {
            cur = f;
        }
        Some(cur.clone())
    };
    assert_eq!(
        head(&value),
        Some(Expr::Const(Name::str("sorryAx"), vec![Level::zero()]))
    );
    let tactic = only_sorry(&env, "user_tactic");
    assert!(!tactic.synthetic);
    assert_eq!(tactic.label, Some(label((9, 2), (9, 7))));
    let failed = only_sorry(&env, "failed");
    assert!(failed.synthetic);
    assert_eq!(failed.label, Some(label((12, 44), (13, 10))));
    let unsolved = only_sorry(&env, "unsolved");
    assert!(unsolved.synthetic);
    assert_eq!(unsolved.label, Some(label((17, 50), (19, 10))));
    assert_eq!(decl(&file, "user_term").status, reasons(true, false, false));
    assert_eq!(
        decl(&file, "user_tactic").status,
        reasons(true, false, false)
    );
    assert_eq!(decl(&file, "failed").status, reasons(false, true, false));
    assert_eq!(decl(&file, "unsolved").status, reasons(false, true, false));
    // No counterpart in Lean (which has a proof term here): OxiLean's tactics build none.
    assert_eq!(decl(&file, "ok").status, reasons(false, false, true));
}

/// A `def` whose value is `sorry` gets `sorryAx.{1}` (its type `Nat` lives in `Type`).
#[test]
fn a_sorry_of_a_type_has_level_one() {
    let (env, file) = run("def sorry_def : Nat := sorry\n");
    assert_eq!(decl(&file, "sorry_def").status, reasons(true, false, false));
    let value = env
        .find(&Name::str("sorry_def"))
        .and_then(|i| i.value().cloned())
        .unwrap_or_else(|| panic!("no value"));
    let mut head = &value;
    while let Expr::App(f, _) = head {
        head = f;
    }
    assert_eq!(
        *head,
        Expr::Const(Name::str("sorryAx"), vec![Level::succ(Level::zero())])
    );
}

/// The violations of the expectation `usable` (`usable.lean`): failed and unsolved proofs are
/// added, so the theorems that use them elaborate and are checked; their own diagnostics are
/// Lean's.
fn usable_violations() -> Vec<String> {
    let (_env, file) = run(USABLE);
    let mut out = Vec::new();
    let expect = [
        ("failed_step", reasons(false, true, false)),
        ("uses_failed_step", DeclStatus::Checked),
        ("unsolved", reasons(false, true, false)),
        ("uses_unsolved", DeclStatus::Checked),
        ("user_sorry", reasons(true, false, false)),
        ("uses_user_sorry", DeclStatus::Checked),
    ];
    for (name, status) in expect {
        let got = decl(&file, name).status;
        if got != status {
            out.push(format!("{name}: {got:?}, expected {status:?}"));
        }
    }
    // Lean's messages of the declarations (the `#print axioms` lines are not commands OxiLean
    // has; Lean's answer to them, `[sorryAx]` for all three users, is the dependency below).
    let lean: Vec<Msg> = vec![
        ("error", 3, 2, 3, 10),
        ("error", 7, 50, 9, 10),
        ("warning", 13, 8, 13, 18),
    ];
    let ours: Vec<Msg> = messages(&file)
        .into_iter()
        .filter(|(m, _)| m.1 < 18)
        .map(|(m, _)| m)
        .collect();
    if ours != lean {
        out.push(format!("diagnostics {ours:?}, Lean {lean:?}"));
    }
    let deps = |name: &str| -> Vec<String> {
        decl(&file, name)
            .unverified_deps
            .iter()
            .map(|n| n.to_string())
            .collect()
    };
    if deps("uses_failed_step") != ["failed_step"] || deps("uses_unsolved") != ["unsolved"] {
        out.push(format!(
            "dependencies on admitted proofs: {:?} {:?}",
            deps("uses_failed_step"),
            deps("uses_unsolved")
        ));
    }
    // A user's sorry is no unverified dependency (Lean: a warning in its own declaration only).
    if !deps("uses_user_sorry").is_empty() {
        out.push(format!(
            "uses_user_sorry depends on {:?}",
            deps("uses_user_sorry")
        ));
    }
    out
}

#[test]
fn failed_proofs_are_added_and_usable() {
    let v = usable_violations();
    assert!(v.is_empty(), "{v:#?}");
}

#[test]
fn fault_admitted_not_added_is_caught() {
    let v = with_fault(TraceFault::AdmittedNotAdded, usable_violations);
    assert!(
        v.iter().any(|x| x.starts_with("uses_failed_step:")),
        "an admitted declaration left out of the environment went unnoticed: {v:?}"
    );
}

/// The violations of the expectation `warnings` (`warnings.lean`): Lean's warnings at Lean's
/// ranges, the statuses, and OxiLean's own diagnostic exactly where a tactic proof ran without
/// a term.
///
/// One difference is part of the expectation, for a reason outside this step (two others are
/// gone: the unknown `hq` of `sorry_and_error`, reported at the identifier 19:10-19:12 since step
/// 2j, and `private` after `def sorry_def : Nat := sorry`, read as a command start since GK-M05,
/// so `sorry_def` has Lean's warning 29:4 and no error at 31:0):
/// - `attr_sorry`: Lean's `simp` linter warns about the lemma (37:2-37:6); OxiLean has no linter.
fn warning_violations() -> Vec<String> {
    let (_env, file) = run(WARNINGS);
    let mut out = Vec::new();
    let expect = [
        ("term_sorry", reasons(true, false, false)),
        ("tactic_sorry", reasons(true, false, false)),
        ("bullet_sorry", reasons(true, false, true)),
        ("tactic_admit", reasons(true, false, false)),
        ("sorry_and_error", reasons(true, true, false)),
        ("exact_sorry", reasons(true, false, true)),
        ("two_sorries", reasons(true, false, false)),
        ("uses_sorried", DeclStatus::Checked),
        ("sorry_def", reasons(true, false, false)),
        ("priv_sorry", reasons(true, false, false)),
        ("Foo.ns_sorry", reasons(true, false, false)),
    ];
    for (name, status) in expect {
        let got = decl(&file, name).status;
        if got != status {
            out.push(format!("{name}: {got:?}, expected {status:?}"));
        }
    }
    let lean_warnings: Vec<Msg> = vec![
        ("warning", 2, 8, 2, 18),
        ("warning", 4, 8, 4, 20),
        ("warning", 7, 8, 7, 20),
        ("warning", 12, 8, 12, 20),
        ("warning", 15, 0, 15, 7),
        ("warning", 22, 8, 22, 19),
        ("warning", 25, 8, 25, 19),
        ("warning", 29, 4, 29, 13),
        ("warning", 31, 16, 31, 26),
        ("warning", 34, 8, 34, 16),
        ("warning", 37, 16, 37, 26),
    ];
    let msgs = messages(&file);
    let sorry_warnings: Vec<Msg> = msgs
        .iter()
        .filter(|(_, stage)| *stage == "sorry")
        .map(|(m, _)| *m)
        .collect();
    if sorry_warnings != lean_warnings {
        out.push(format!(
            "sorry warnings {sorry_warnings:?}, Lean {lean_warnings:?}"
        ));
    }
    let unverified: Vec<Msg> = msgs
        .iter()
        .filter(|(_, stage)| *stage == "unverified")
        .map(|(m, _)| *m)
        .collect();
    let expected_unverified: Vec<Msg> = vec![("warning", 7, 8, 7, 20), ("warning", 22, 8, 22, 19)];
    if unverified != expected_unverified {
        out.push(format!(
            "unverified diagnostics {unverified:?}, expected {expected_unverified:?}"
        ));
    }
    let errors: Vec<Msg> = msgs
        .iter()
        .filter(|(m, _)| m.0 == "error")
        .map(|(m, _)| *m)
        .collect();
    let expected_errors: Vec<Msg> = vec![("error", 19, 10, 19, 12)];
    if errors != expected_errors {
        out.push(format!("errors {errors:?}, expected {expected_errors:?}"));
    }
    out
}

#[test]
fn sorry_warnings_are_lean_s() {
    let v = warning_violations();
    assert!(v.is_empty(), "{v:#?}");
}

#[test]
fn fault_user_sorry_as_unverified_is_caught() {
    let v = with_fault(TraceFault::UserSorryAsUnverified, warning_violations);
    assert!(
        v.iter().any(|x| x.starts_with("term_sorry:")),
        "the user's sorry reported as an unverified proof went unnoticed: {v:?}"
    );
}

/// The violations of the expectation `caller-rule`: the statuses and [`FileElab::first_blocker`]
/// on files that pass and fail a command that promises verification.
fn caller_rule_violations() -> Vec<String> {
    let mut out = Vec::new();
    // Only the user's sorry: Lean's warning, and the file passes.
    let (_, file) = run("theorem t (p : Prop) : p := sorry\n");
    if file.first_blocker().is_some() {
        out.push(format!(
            "user sorry only: blocked by {:?}",
            file.first_blocker()
        ));
    }
    // A tactic proof without a term: the file fails on the unverified outcome.
    let src = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
    let (_, file) = run(src);
    if decl(&file, "t").status != reasons(false, false, true) {
        out.push(format!(
            "tactic proof: status {:?}",
            decl(&file, "t").status
        ));
    }
    match file.first_blocker() {
        Some(CheckBlocker::Unverified(d)) if matches!(d.cause, DiagnosticCause::Unverified(_)) => {}
        other => out.push(format!("tactic proof: blocker {other:?}")),
    }
    if !file.is_ok() {
        out.push("tactic proof: the unverified outcome is an error".to_string());
    }
    // The first blocker in source order: an error after an unverified proof is not first.
    let src2 = format!("{src}theorem bad (p q : Prop) (hp : p) : q := hp\n");
    let (_, file) = run(&src2);
    match file.first_blocker() {
        Some(CheckBlocker::Unverified(_)) => {}
        other => out.push(format!("unverified then error: blocker {other:?}")),
    }
    // A term proof the kernel checked: passes.
    let (_, file) = run("theorem t (p : Prop) (hp : p) : p := hp\n");
    if decl(&file, "t").status != DeclStatus::Checked || file.first_blocker().is_some() {
        out.push(format!(
            "term proof: {:?} {:?}",
            decl(&file, "t").status,
            file.first_blocker()
        ));
    }
    // Two files sharing an environment (as `oxilake check` does): the second uses a theorem
    // whose tactic proof the kernel did not check, and fails although it checks in full itself.
    let (mut env, _) = environment(EnvSetup::Prelude);
    let _first = run_in(&mut env, src);
    let second = run_in(&mut env, "theorem u (p : Prop) (hp : p) : p := t p hp\n");
    match second.first_blocker() {
        Some(CheckBlocker::UnverifiedDependency { on, .. })
            if on.iter().map(|n| n.to_string()).eq(["t".to_string()]) => {}
        other => out.push(format!("dependency across files: blocker {other:?}")),
    }
    // A theorem that uses one with the user's sorry passes (Lean: no warning there).
    let (mut env, _) = environment(EnvSetup::Prelude);
    let _first = run_in(&mut env, "theorem s (p : Prop) : p := sorry\n");
    let second = run_in(&mut env, "theorem u (p : Prop) : p := s p\n");
    if second.first_blocker().is_some() {
        out.push(format!(
            "user sorry dependency: {:?}",
            second.first_blocker()
        ));
    }
    out
}

#[test]
fn the_caller_rule_fails_unverified_proofs_only() {
    let v = caller_rule_violations();
    assert!(v.is_empty(), "{v:#?}");
}

#[test]
fn fault_unverified_as_checked_is_caught() {
    let v = with_fault(TraceFault::UnverifiedAsChecked, caller_rule_violations);
    assert!(
        v.iter().any(|x| x.starts_with("tactic proof: status")),
        "an unverified proof reported as checked went unnoticed (status): {v:?}"
    );
    assert!(
        v.iter().any(|x| x.starts_with("tactic proof: blocker")),
        "an unverified proof reported as checked went unnoticed (caller rule): {v:?}"
    );
}

/// The counts per reason on `warnings.lean`.
#[test]
fn counts_per_reason() {
    let (_, file) = run(WARNINGS);
    let counts = file.admitted_counts();
    // term, tactic, bullet, admit, example, sorry_and_error, exact, two, def, priv, ns, attr
    // (`sorry_def` before `private`: Lean's warning 29:4, since GK-M05 also OxiLean's).
    assert_eq!(counts.user_sorry, 12, "{counts:?}");
    assert_eq!(counts.proof_failed, 1, "{counts:?}");
    assert_eq!(counts.without_term, 2, "{counts:?}");
    assert_eq!(file.admitted_count(AdmitReason::TacticWithoutTerm), 2);
}

/// The legacy pipelines keep their old behaviour: `sorry` is no name there, and a
/// solved tactic proof fails the command. Since step 2j the proof is a placeholder (never the
/// bare constant `sorry`), and the command fails with the placeholder's error instead of the
/// kernel's "unknown constant: sorry"; the declaration is still not added.
#[test]
fn legacy_pipelines_do_not_admit() {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let opts = FrontendOptions::legacy(super::LegacyPipeline::Lsp);
    let file = elaborate_source(
        "theorem t (p : Prop) : p := sorry\ntheorem u (p : Prop) (hp : p) : p := by\n  exact hp\n",
        &mut env,
        &opts,
    );
    // `sorry` is a keyword of Lean, never an unknown name; a placeholder is OxiLean's limit:
    // neither is charged to the user (the verdict's reverse default).
    assert_eq!(file.decls[0].status, DeclStatus::Unsupported);
    assert_eq!(file.decls[1].status, DeclStatus::Unsupported);
    assert!(file
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error
            && matches!(d.cause, DiagnosticCause::Unimplemented(_))));
    assert!(env.find(&Name::str("u")).is_none());
}
