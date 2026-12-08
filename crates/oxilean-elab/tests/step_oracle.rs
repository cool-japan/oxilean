//! Gate: OxiLean's traced tactic steps against real Lean's infoview records
//! (`tests/fixtures/steps/`, see its README).
//!
//! Every fixture is elaborated by the file frontend with tactic tracing on, and each written
//! tactic Lean recorded is compared with OxiLean's steps ([`compare`]): the written path, the
//! source range in bytes, the number of runs, per run the goals before and after (count, case
//! tags, hypothesis names, and the target text where the printers agree by construction, see
//! `GoalView::printers_agree`), and whether the tactic owns a reported error; per declaration,
//! the block-level "unsolved goals" errors.
//!
//! The expectations, each by name (a violation names the expectation it breaks):
//! - `decl-name`: declarations are matched by name; at the start of every Lean declaration
//!   OxiLean's command (if any) has Lean's name (a range that ran into the next command made
//!   the gate compare other declarations than it named, GK-B05);
//! - `differs`: no compared tactic differs from Lean, except the ones pinned in
//!   [`pins::DIFFERS`] (none);
//! - `diagnostics`: every declaration OxiLean elaborated (kernel-checked, admitted, or with
//!   traced `by` blocks) has Lean's errors and warnings, by severity and byte range, plus
//!   exactly one `Unverified` diagnostic when it was admitted for a tactic proof without a term
//!   (OxiLean's own outcome; counted in `pins::COUNTS.unverified_diagnostics`);
//! - `selection`: the range a declaration's warnings go to (its name as written) is Lean's
//!   selection range;
//! - `admitted`: the admitted declarations and their reasons are exactly [`pins::ADMITTED`];
//! - `kernel-sorry`: no kernel error `unknown constant: sorry` (solved tactic proofs are
//!   admitted, not the bare constant `sorry`);
//! - `unsupported`: the steps that are the named outcome `unsupported tactic: <name>` do not grow
//!   per name beyond [`pins::UNSUPPORTED`], and no written tactic is unsupported or skipped after
//!   one beyond the pinned counts;
//! - `not-elaborated`: a declaration with written tactics whose `by` blocks OxiLean does not
//!   reach is pinned by name with its reason in [`pins::NOT_ELABORATED`] (growth fails);
//! - `compared-decls`: every declaration of [`pins::COMPARED`] is still compared;
//! - `counts`: the totals of [`pins::COUNTS`] (written tactics, Lean runs, targets compared and
//!   skipped, admitted declarations per reason, diagnostics compared);
//! - `new-nodes`: every step that is a node of Lean's tree other than a written tactic's run
//!   (the `by` token, the parts of `intro` / `rw` / `cases … with`, the alternative and `case`
//!   headers, the separators) equals Lean's canonical node of the same byte range (goals
//!   before and after), and their numbers per kind are [`pins::NEW_NODES`] (planted faults:
//!   merged `intro` parts, dropped `rw` rule parts, alternatives without a header, a `case`
//!   header covering its body);
//! - `loose-bvar`: no goal OxiLean shows has a loose bound variable (`#0`);
//! - `keys`: goal keys are the same in two elaborations of the same source (with another file
//!   elaborated in between), and every goal a step creates has that step's path and run.
//!
//! Each expectation has a planted fault below that turns it red.

#[path = "step_oracle/compare.rs"]
mod compare;
mod data_gate;
#[path = "step_oracle/pins.rs"]
mod pins;
#[path = "step_oracle/records.rs"]
mod records;

use compare::{compare_fixture, reasons_text, Outcome, Report};
use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use oxilean_elab::tactic::trace::{with_fault, GoalOrigin, StepKind, TraceFault};
use std::collections::BTreeMap;

fn elaborate(src: &str) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    elaborate_source(src, &mut env, &FrontendOptions::default())
}

/// Every fixture elaborated and compared; `edit` may change a fixture's source first (for the
/// planted faults).
fn run_all_with(edit: &dyn Fn(&str, String) -> String) -> Report {
    let mut report = Report::default();
    for name in records::fixture_names() {
        let records = records::load(&name);
        let file = elaborate(&edit(&name, records::source(&name)));
        compare_fixture(&name, &records, &file, &mut report);
    }
    report
}

fn run_all() -> Report {
    run_all_with(&|_, src| src)
}

/// A broken expectation.
#[derive(Debug)]
struct Violation {
    expectation: &'static str,
    detail: String,
}

fn violation(expectation: &'static str, detail: String) -> Violation {
    Violation {
        expectation,
        detail,
    }
}

/// The expectations of the module documentation, checked on `report`.
fn check(report: &Report) -> Vec<Violation> {
    let mut out = Vec::new();
    for m in &report.decl_name_mismatches {
        out.push(violation("decl-name", m.clone()));
    }
    for t in &report.tactics {
        match &t.outcome {
            Outcome::Differs(why) => {
                let pinned = pins::DIFFERS
                    .iter()
                    .any(|(f, d, p)| *f == t.fixture && *d == t.decl && *p == t.path.as_slice())
                    || pins::ENVIRONMENT_GAPS.iter().any(|(f, d, p, _)| {
                        *f == t.fixture && *d == t.decl && *p == t.path.as_slice()
                    });
                if !pinned {
                    out.push(violation(
                        "differs",
                        format!("{} {} {:?} {:?}: {why}", t.fixture, t.decl, t.path, t.text),
                    ));
                }
            }
            Outcome::Equal | Outcome::Unsupported(_) | Outcome::NotRunAfterUnsupported => {}
        }
    }
    let pinned: BTreeMap<&str, usize> = pins::UNSUPPORTED.iter().copied().collect();
    for (name, count) in &report.unsupported_steps {
        let limit = pinned.get(name.as_str()).copied().unwrap_or(0);
        if *count > limit {
            out.push(violation(
                "unsupported",
                format!("{count} steps `unsupported tactic: {name}`, pinned {limit}"),
            ));
        }
    }
    let written_unsupported = report.count(|o| matches!(o, Outcome::Unsupported(_)));
    let after_unsupported = report.count(|o| *o == Outcome::NotRunAfterUnsupported);
    if written_unsupported > pins::COUNTS.written_unsupported
        || after_unsupported > pins::COUNTS.not_run_after_unsupported
    {
        out.push(violation(
            "unsupported",
            format!(
                "written tactics unsupported {written_unsupported} (pinned {}), not run after one {after_unsupported} (pinned {})",
                pins::COUNTS.written_unsupported,
                pins::COUNTS.not_run_after_unsupported
            ),
        ));
    }
    for d in report
        .decls
        .iter()
        .filter(|d| d.has_tactics && !d.elaborated)
    {
        let reason = d.reason.clone().unwrap_or_default();
        let pinned = pins::NOT_ELABORATED
            .iter()
            .any(|(f, n, r)| *f == d.fixture && *n == d.decl && *r == reason);
        if !pinned {
            out.push(violation(
                "not-elaborated",
                format!("{} {}: {reason:?} is not pinned", d.fixture, d.decl),
            ));
        }
    }
    for (f, n) in pins::COMPARED {
        let compared = report
            .decls
            .iter()
            .any(|d| d.fixture == *f && d.decl == *n && d.elaborated);
        if !compared {
            out.push(violation(
                "compared-decls",
                format!("{f} {n} is no longer compared"),
            ));
        }
    }
    let measured = pins::Counts {
        written: report.tactics.len(),
        equal: report.count(|o| *o == Outcome::Equal),
        written_unsupported,
        not_run_after_unsupported: after_unsupported,
        lean_runs: report.lean_runs,
        targets_compared: report.targets_compared,
        targets_equal: report.targets_equal,
        targets_skipped: report.targets_skipped,
        kernel_sorry_errors: report.kernel_sorry_errors,
        admitted_user_sorry: report.admitted.iter().filter(|a| a.2.user_sorry).count(),
        admitted_proof_failed: report.admitted.iter().filter(|a| a.2.proof_failed).count(),
        admitted_unsupported_tactic: report
            .admitted
            .iter()
            .filter(|a| a.2.unsupported_tactic)
            .count(),
        admitted_without_term: report.admitted.iter().filter(|a| a.2.without_term).count(),
        unverified_diagnostics: report.unverified_diagnostics,
        diag_compared: report.diag_compared,
        diag_not_compared: report.diag_not_compared,
        selection_compared: report.selection_compared,
    };
    if measured != pins::COUNTS {
        out.push(violation(
            "counts",
            format!("measured {measured:?}, pinned {:?}", pins::COUNTS),
        ));
    }
    for g in &report.loose_bvar_goals {
        out.push(violation("loose-bvar", g.replace('\n', " ; ")));
    }
    for m in &report.diag_mismatches {
        let explained = pins::DIAG_EXPLAINED
            .iter()
            .any(|(f, d, cause, _)| m.starts_with(&format!("{f} {d}: ")) && m.contains(cause));
        if !explained {
            out.push(violation("diagnostics", m.clone()));
        }
    }
    for (f, d, cause, _) in pins::DIAG_EXPLAINED {
        let used = report
            .diag_mismatches
            .iter()
            .any(|m| m.starts_with(&format!("{f} {d}: ")) && m.contains(cause));
        if !used {
            out.push(violation(
                "diagnostics",
                format!("{f} {d}: pinned difference ({cause}) is gone"),
            ));
        }
    }
    for m in &report.selection_mismatches {
        out.push(violation("selection", m.clone()));
    }
    let measured: BTreeMap<(String, String), String> = report
        .admitted
        .iter()
        .map(|(f, d, r)| ((f.clone(), d.clone()), reasons_text(*r)))
        .collect();
    let pinned: BTreeMap<(String, String), String> = pins::ADMITTED
        .iter()
        .map(|(f, d, r)| ((f.to_string(), d.to_string()), r.to_string()))
        .collect();
    for (key, reasons) in &measured {
        match pinned.get(key) {
            Some(p) if p == reasons => {}
            Some(p) => out.push(violation(
                "admitted",
                format!("{} {}: admitted for {reasons}, pinned {p}", key.0, key.1),
            )),
            None => out.push(violation(
                "admitted",
                format!("{} {}: admitted for {reasons}, not pinned", key.0, key.1),
            )),
        }
    }
    for key in pinned.keys().filter(|k| !measured.contains_key(*k)) {
        out.push(violation(
            "admitted",
            format!("{} {}: pinned as admitted, but it is not", key.0, key.1),
        ));
    }
    if (report.lean_errors_compared, report.lean_errors_not_compared) != pins::LEAN_ERRORS {
        out.push(violation(
            "diagnostics",
            format!(
                "Lean errors compared / not compared ({}, {}), pinned {:?}",
                report.lean_errors_compared,
                report.lean_errors_not_compared,
                pins::LEAN_ERRORS
            ),
        ));
    }
    let measured_elab: Vec<(String, String, String)> = report.elab_error_not_compared.clone();
    let pinned_elab: Vec<(String, String, String)> = pins::ELAB_ERROR_NOT_COMPARED
        .iter()
        .map(|(f, d, r)| (f.to_string(), d.to_string(), r.to_string()))
        .collect();
    if measured_elab != pinned_elab {
        out.push(violation(
            "elab-error-decls",
            format!("measured {measured_elab:?}, pinned {pinned_elab:?}"),
        ));
    }
    let mut after_outcome: BTreeMap<String, usize> = BTreeMap::new();
    for m in &report.new_node_mismatches {
        let key = pins::NEW_NODES_AFTER_OUTCOME
            .iter()
            .find(|(f, d, _)| m.starts_with(&format!("{f} {d} ")))
            .map(|(f, d, _)| format!("{f} {d}"));
        match key {
            Some(k) => *after_outcome.entry(k).or_default() += 1,
            None => out.push(violation("new-nodes", m.clone())),
        }
    }
    for (f, d, n) in pins::NEW_NODES_AFTER_OUTCOME {
        let got = after_outcome.get(&format!("{f} {d}")).copied().unwrap_or(0);
        if got != *n {
            out.push(violation(
                "new-nodes",
                format!("{f} {d}: {got} nodes differ after its outcome, pinned {n}"),
            ));
        }
    }
    let pinned_nodes: BTreeMap<String, usize> = pins::NEW_NODES
        .iter()
        .map(|(k, n)| (k.to_string(), *n))
        .collect();
    if report.new_nodes_equal != pinned_nodes {
        out.push(violation(
            "new-nodes",
            format!(
                "equal by kind {:?}, pinned {pinned_nodes:?}",
                report.new_nodes_equal
            ),
        ));
    }
    if report.kernel_sorry_errors > 0 {
        out.push(violation(
            "kernel-sorry",
            format!(
                "{} kernel errors `unknown constant: sorry`",
                report.kernel_sorry_errors
            ),
        ));
    }
    out
}

fn assert_clean(violations: &[Violation]) {
    if !violations.is_empty() {
        let lines: Vec<String> = violations
            .iter()
            .map(|v| format!("[{}] {}", v.expectation, v.detail))
            .collect();
        panic!(
            "{} broken expectations:\n{}",
            violations.len(),
            lines.join("\n")
        );
    }
}

fn broken<'a>(violations: &'a [Violation], expectation: &str) -> Vec<&'a Violation> {
    violations
        .iter()
        .filter(|v| v.expectation == expectation)
        .collect()
}

#[test]
fn steps_equal_lean() {
    if crate::data_gate::absent() {
        return;
    }
    assert_clean(&check(&run_all()));
}

/// The goal keys of every traced step of `file`, with their parents, as text.
fn key_record(file: &FileElab) -> Vec<String> {
    let mut out = Vec::new();
    for d in &file.decls {
        let Some(trace) = &d.trace else { continue };
        for s in &trace.steps {
            let keys = |goals: &[oxilean_elab::tactic::trace::GoalView]| -> Vec<String> {
                goals
                    .iter()
                    .map(|g| {
                        let parent = g.parent.as_ref().map(|p| p.to_string()).unwrap_or_default();
                        format!("{}<{parent}", g.key)
                    })
                    .collect()
            };
            out.push(format!(
                "{} {:?} run {} before {:?} after {:?}",
                trace.decl,
                s.path,
                s.run,
                keys(&s.goals_before),
                keys(&s.goals_after)
            ));
        }
    }
    out
}

/// The `keys` expectation: the same keys in two elaborations of `s07` (with `s03` elaborated in
/// between, so a process-global counter would have moved), and the path and run of the creating
/// step in every key a tactic step creates.
fn key_violations() -> Vec<Violation> {
    let first = elaborate(&records::source("s07_structure_combinators"));
    let between = elaborate(&records::source("s03_intro_exact_apply"));
    let again = elaborate(&records::source("s07_structure_combinators"));
    let mut out = Vec::new();
    let (a, b) = (key_record(&first), key_record(&again));
    if a != b {
        let diff = a
            .iter()
            .zip(&b)
            .find(|(x, y)| x != y)
            .map(|(x, y)| format!("{x}\n  vs {y}"))
            .unwrap_or_else(|| format!("{} vs {} steps", a.len(), b.len()));
        out.push(violation(
            "keys",
            format!("keys differ between elaborations: {diff}"),
        ));
    }
    for file in [&first, &between] {
        for d in &file.decls {
            let Some(trace) = &d.trace else { continue };
            for s in trace.steps.iter().filter(|s| s.kind == StepKind::Tactic) {
                let Some(path) = &s.path else { continue };
                for g in s
                    .goals_after
                    .iter()
                    .filter(|g| g.key.origin == GoalOrigin::Step)
                {
                    let own = g.key.step == *path && g.key.run == s.run;
                    let inherited = s.goals_before.iter().any(|b| b.key == g.key);
                    if !own && !inherited {
                        out.push(violation(
                            "keys",
                            format!(
                                "{}: step {path:?} run {} created a goal keyed {}",
                                trace.decl, s.run, g.key
                            ),
                        ));
                    }
                }
            }
        }
    }
    out
}

#[test]
fn goal_keys_are_deterministic() {
    if crate::data_gate::absent() {
        return;
    }
    assert_clean(&key_violations());
}

// ---- Planted faults: each one turns its expectation red. ----

#[test]
fn fault_keys_from_global_counter_is_caught() {
    let violations = with_fault(TraceFault::KeysFromGlobalCounter, key_violations);
    assert!(
        !broken(&violations, "keys").is_empty(),
        "keys taken from the global counter went unnoticed"
    );
}

#[test]
fn fault_intro_without_instantiation_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = with_fault(TraceFault::IntroWithoutInstantiation, || check(&run_all()));
    let loose = broken(&violations, "loose-bvar");
    assert!(
        loose.iter().any(|v| v.detail.contains("#0")),
        "an intro without instantiation (a goal showing #0) went unnoticed: {violations:?}"
    );
}

#[test]
fn fault_failure_stops_trace_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = with_fault(TraceFault::FailureStopsTrace, || check(&run_all()));
    let differs = broken(&violations, "differs");
    // A failure inside a bullet / a `case` body is recovered there in Lean, and the tactics
    // after it run. (In `s10_fail_mid` the failure is at the top of the block, where Lean stops
    // the rest too, so the fault does not change it.)
    for decl in [
        "s11_fail_nested fail_in_bullet",
        "s11_fail_nested fail_in_case",
    ] {
        assert!(
            differs.iter().any(|v| v.detail.starts_with(decl)),
            "a failing step stopping the trace went unnoticed in {decl}: {violations:?}"
        );
    }
}

#[test]
fn fault_forget_exact_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = with_fault(TraceFault::ForgetExact, || check(&run_all()));
    assert!(
        broken(&violations, "unsupported")
            .iter()
            .any(|v| v.detail.contains("unsupported tactic: exact")),
        "a supported tactic turning unsupported went unnoticed: {violations:?}"
    );
}

#[test]
fn fault_declaration_no_longer_elaborated_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    // `and_swap_rcases` loses its by-block: an unknown name in its statement.
    let edit = |name: &str, src: String| {
        if name == "s04_cases_rcases_obtain" {
            src.replacen("(h : p ∧ q) : q ∧ p", "(h : p ∧ qq) : q ∧ p", 1)
        } else {
            src
        }
    };
    let violations = check(&run_all_with(&edit));
    assert!(
        !broken(&violations, "not-elaborated").is_empty(),
        "a declaration that stopped elaborating went unnoticed (not-elaborated)"
    );
    assert!(
        broken(&violations, "compared-decls")
            .iter()
            .any(|v| v.detail.contains("and_swap_rcases")),
        "a declaration that stopped elaborating went unnoticed (compared-decls): {violations:?}"
    );
}

#[test]
fn fault_explained_error_reported_again_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = with_fault(
        TraceFault::ExplainedErrorReportedAgain,
        || check(&run_all()),
    );
    let diagnostics = broken(&violations, "diagnostics");
    assert!(
        diagnostics
            .iter()
            .any(|v| v.detail.starts_with("s11_fail_nested fail_in_bullet:")),
        "a failed proof reported twice went unnoticed: {violations:?}"
    );
}

#[test]
fn fault_unverified_as_checked_breaks_the_admitted_pins() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = with_fault(TraceFault::UnverifiedAsChecked, || check(&run_all()));
    let admitted = broken(&violations, "admitted");
    assert!(
        admitted.iter().any(|v| v
            .detail
            .starts_with("s03_intro_exact_apply imp_trans: pinned as admitted")),
        "an unverified proof reported as checked went unnoticed: {violations:?}"
    );
    assert!(!broken(&violations, "counts").is_empty());
}

#[test]
fn fault_user_sorry_as_unverified_breaks_the_diagnostics() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = with_fault(TraceFault::UserSorryAsUnverified, || check(&run_all()));
    assert!(
        broken(&violations, "diagnostics")
            .iter()
            .any(|v| v.detail.starts_with("s12_unsolved_sorry with_sorry_term:")),
        "the user's sorry reported as unverified went unnoticed (diagnostics): {violations:?}"
    );
    assert!(
        broken(&violations, "admitted")
            .iter()
            .any(|v| v.detail.starts_with("s12_unsolved_sorry with_sorry_term:")),
        "the user's sorry reported as unverified went unnoticed (admitted): {violations:?}"
    );
}

#[test]
fn fault_selection_at_the_command_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = with_fault(TraceFault::SelectionAtCommand, || check(&run_all()));
    assert!(
        !broken(&violations, "selection").is_empty(),
        "a declaration's name range at the whole command went unnoticed: {violations:?}"
    );
}

#[test]
fn fault_no_admitting_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    // Without admitting, a solved tactic proof is a placeholder (step 2j: never the bare
    // constant `sorry`), so the declarations admitted for their reasons are gone.
    let violations = with_fault(TraceFault::NoAdmitting, || check(&run_all()));
    assert!(
        broken(&violations, "admitted")
            .iter()
            .any(|v| v.detail.contains("pinned as admitted, but it is not")),
        "solved proofs without admitting went unnoticed: {violations:?}"
    );
}

#[test]
fn fault_count_change_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let mut report = run_all();
    report.targets_skipped += 1;
    assert!(!broken(&check(&report), "counts").is_empty());
}

/// Runs the gate under `fault` and asserts that `new-nodes` breaks with a detail naming `what`.
fn assert_new_nodes_broken(fault: TraceFault, what: &str) {
    let violations = with_fault(fault, || check(&run_all()));
    let broken_nodes = broken(&violations, "new-nodes");
    assert!(
        broken_nodes.iter().any(|v| v.detail.contains(what)),
        "{fault:?} went unnoticed by new-nodes (looked for {what:?}): {violations:?}"
    );
}

#[test]
fn fault_merged_intro_parts_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    assert_new_nodes_broken(TraceFault::MergedIntroParts, "\"intro hpq hqr hp\"");
}

#[test]
fn fault_rw_rule_parts_dropped_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    // The parts left equal when the `rw` rule parts are dropped: 71 of the 82 pinned (fixer
    // round 3e: the `r3e_` fixtures add 9 parts, one a `rw` rule of `r3e_d2 z11`); 72 of 83
    // since step 5 (`tui-r3-fix2`, D2): `z11`'s `]` is equal now (its `rw` closes the goal);
    // 78 of 90 with the class fixtures `r3f_*` (7 parts more, one `rw` rule of
    // `r3f_cases_literal c7`); 79 of 91 with the class fixtures `r3g_*` (the `intro h` of
    // `r3g_specialize sp4`, no `rw` rule); 81 of 93 with the class fixtures `r3j_*` (the two
    // parts of `r3j_failed_run fr6`'s `intro h`, no `rw` rule).
    assert_new_nodes_broken(TraceFault::RwRulePartsDropped, "\"Part\": 81");
}

#[test]
fn fault_alt_headers_without_step_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    assert_new_nodes_broken(TraceFault::AltHeadersWithoutStep, "equal by kind");
}

#[test]
fn fault_case_header_covering_its_body_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    assert_new_nodes_broken(TraceFault::CaseHeaderCoversBody, "CaseHeader");
}

/// The tactic names of `names` without a written tactic of that name whose step equals Lean's
/// record on the fixtures.
fn uncompared_names(report: &Report, names: &[&str]) -> Vec<String> {
    names
        .iter()
        .filter(|name| {
            !report.tactics.iter().any(|t| {
                t.outcome == Outcome::Equal && t.text.split_whitespace().next() == Some(**name)
            })
        })
        .map(|n| n.to_string())
        .collect()
}

/// GK-B01: every tactic that can yield a step other than `unsupported tactic` (the structured
/// table and the leaf dispatcher's compared list) has a written tactic on the fixtures whose step
/// equals Lean's record.
#[test]
fn every_steppable_tactic_is_compared() {
    if crate::data_gate::absent() {
        return;
    }
    let names = oxilean_elab::tactic::trace::leaf::steppable_tactic_names();
    let missing = uncompared_names(&run_all(), &names);
    assert!(
        missing.is_empty(),
        "tactics shown as steps without a compared Lean record: {missing:?}"
    );
}

/// Planted fault of [`every_steppable_tactic_is_compared`]: `simp` added to the list.
#[test]
fn planted_fault_simp_on_the_list_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let mut names = oxilean_elab::tactic::trace::leaf::steppable_tactic_names();
    names.push("simp");
    let missing = uncompared_names(&run_all(), &names);
    assert!(
        missing.iter().any(|n| n == "simp"),
        "`simp` on the list without a compared record went unnoticed: {missing:?}"
    );
}

/// GK-B03/B04: a term of `exact` that fails to elaborate stands as `sorry` (Lean's
/// `errToSorry`); with the fault it fails the tactic and the gate sees the difference.
#[test]
fn fault_term_error_not_sorried_is_caught() {
    if crate::data_gate::absent() {
        return;
    }
    let violations = with_fault(TraceFault::TermErrorNotSorried, || check(&run_all()));
    assert!(
        !broken(&violations, "differs").is_empty(),
        "a failed term failing its tactic went unnoticed: {violations:?}"
    );
}
