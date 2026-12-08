//! OxiLean's traced steps compared with Lean's records, written tactic by written tactic.
//!
//! For every written tactic Lean recorded in a declaration OxiLean elaborated far enough to run
//! its `by` blocks, the runs are compared: the written path, the source range (UTF-8 bytes), the
//! number of runs, per run the number of goals before and after, every goal's case tag and
//! hypothesis names, and whether the tactic owns a reported error. Targets are compared as text
//! only where OxiLean's printer spells them as Lean's by construction
//! (`GoalView::printers_agree`: local names, `→`, `∧`, `∨`, `↔`, `¬`, `True`, `False`, `=`
//! between locals); elsewhere (numerals, arithmetic, binders, applications of constants) the
//! notation may differ and the target is not compared.

use super::records::{LeanDecl, LeanGoal, Records};
use oxilean_elab::admit::AdmitReasons;
use oxilean_elab::frontend::{
    DeclElab, DeclStatus, DiagnosticCause, FileElab, FrontendDiagnostic, Severity,
};
use oxilean_elab::tactic::trace::{DeclTrace, GoalView, StepKind, TraceStep};
use oxilean_kernel::{KernelError, Name};
use std::collections::BTreeMap;

/// What became of one written tactic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every compared field equals Lean's.
    Equal,
    /// OxiLean's step is the named outcome `unsupported tactic: <name>`.
    Unsupported(String),
    /// Lean ran it; OxiLean did not, because an unsupported tactic before it stopped its
    /// sequence.
    NotRunAfterUnsupported,
    /// A compared field differs (the reason says which).
    Differs(String),
}

/// The comparison of one written tactic.
#[derive(Clone, Debug)]
pub struct TacticResult {
    pub fixture: String,
    pub decl: String,
    pub path: Vec<usize>,
    pub text: String,
    pub outcome: Outcome,
}

/// One declaration of a fixture.
#[derive(Clone, Debug)]
pub struct DeclResult {
    pub fixture: String,
    pub decl: String,
    /// Whether OxiLean ran its `by` blocks (it has a trace), or it has none (no tactics).
    pub elaborated: bool,
    /// Why OxiLean did not reach its `by` blocks: its first diagnostic, normalized.
    pub reason: Option<String>,
    /// Whether the declaration has written tactics in Lean.
    pub has_tactics: bool,
}

/// Everything the gate measures.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub tactics: Vec<TacticResult>,
    pub decls: Vec<DeclResult>,
    /// Lean step runs in the compared declarations.
    pub lean_runs: usize,
    /// Goals whose target was compared as text / equal.
    pub targets_compared: usize,
    pub targets_equal: usize,
    /// Goals whose target was not compared (printers may differ).
    pub targets_skipped: usize,
    /// OxiLean's unsupported steps by tactic name (all fixtures).
    pub unsupported_steps: BTreeMap<String, usize>,
    /// Rendered OxiLean goals that show a loose bound variable (`#0`).
    pub loose_bvar_goals: Vec<String>,
    /// Kernel errors `unknown constant: sorry` in all fixtures (the bare constant a solved proof
    /// was before admitted proofs; must stay 0).
    pub kernel_sorry_errors: usize,
    /// Declarations OxiLean admitted: (fixture, declaration, reasons).
    pub admitted: Vec<(String, String, AdmitReasons)>,
    /// `Unverified` diagnostics (OxiLean's own outcome for a tactic proof without a term): the
    /// one diagnostic Lean has no counterpart for.
    pub unverified_diagnostics: usize,
    /// Declarations whose diagnostics were compared with Lean's messages.
    pub diag_compared: usize,
    /// Declarations whose diagnostics differ from Lean's (by severity and byte range).
    pub diag_mismatches: Vec<String>,
    /// Declarations not compared (OxiLean did not elaborate them).
    pub diag_not_compared: usize,
    /// Selection ranges (name as written) compared with Lean's.
    pub selection_compared: usize,
    /// Selection ranges that differ.
    pub selection_mismatches: Vec<String>,
    /// The steps that are nodes of Lean's tree other than a written tactic's run (the `by`
    /// token, parts, headers, separators), equal to Lean's node of the same range, by kind.
    pub new_nodes_equal: BTreeMap<String, usize>,
    /// Those that differ from Lean's node, or have no Lean node of their range.
    pub new_node_mismatches: Vec<String>,
    /// Declarations OxiLean declared after a term failed ([`AdmitReasons::elab_error`]) where
    /// Lean reports no error at that term (OxiLean could not elaborate what Lean elaborates):
    /// not compared, with their first diagnostic.
    pub elab_error_not_compared: Vec<(String, String, String)>,
    /// Lean declarations at whose start OxiLean has a command of another name (`decl-name`).
    pub decl_name_mismatches: Vec<String>,
    /// Lean's error messages in the declarations whose diagnostics were compared / in the
    /// others.
    pub lean_errors_compared: usize,
    pub lean_errors_not_compared: usize,
}

/// `user_sorry`, `proof_failed`, `without_term`, joined by `+`.
pub fn reasons_text(r: AdmitReasons) -> String {
    let mut parts = Vec::new();
    if r.user_sorry {
        parts.push("user_sorry");
    }
    if r.proof_failed {
        parts.push("proof_failed");
    }
    if r.unsupported_tactic {
        parts.push("unsupported_tactic");
    }
    if r.without_term {
        parts.push("without_term");
    }
    if r.elab_error {
        parts.push("elab_error");
    }
    if r.unimplemented {
        parts.push("unimplemented");
    }
    parts.join("+")
}

impl Report {
    /// Written tactics per outcome kind.
    pub fn count(&self, f: impl Fn(&Outcome) -> bool) -> usize {
        self.tactics.iter().filter(|t| f(&t.outcome)).count()
    }
}

fn decl_label(lean_name: &Option<String>, cmd: usize) -> String {
    lean_name
        .clone()
        .unwrap_or_else(|| format!("<example cmd {cmd}>"))
}

/// A command Lean records without a name: an `example` (OxiLean names it `_example_<n>`) or
/// a command without a name.
fn nameless(d: &DeclElab) -> bool {
    d.name.is_none() || d.kind == oxilean_elab::frontend::CommandKind::Example
}

/// The OxiLean command that stands for Lean's declaration `lean`: by name (Lean's full name,
/// or its last components as written inside a `namespace`; the closest one to Lean's start
/// when several match); for an `example` or an anonymous `instance`, the nameless command
/// whose range holds Lean's start byte. Declarations are matched by name since GK-B05: a
/// match by position compared other declarations whenever a range ran into the next command.
fn oxi_decl<'a>(file: &'a FileElab, lean: &LeanDecl) -> Option<&'a DeclElab> {
    match &lean.name {
        Some(full) => file
            .decls
            .iter()
            .filter(|d| {
                // Lean's record prints the name with `Name.toString` (`«my weird name»`).
                d.name
                    .as_deref()
                    .map(oxilean_parse::lean_name::to_lean_string)
                    .is_some_and(|n| *full == n || full.ends_with(&format!(".{n}")))
            })
            .min_by_key(|d| d.bytes.start.abs_diff(lean.bytes.0)),
        None => file
            .decls
            .iter()
            .filter(|d| {
                nameless(d)
                    && d.bytes.start <= lean.bytes.0
                    && lean.bytes.0 < d.bytes.end.max(d.bytes.start + 1)
            })
            .min_by_key(|d| d.bytes.end - d.bytes.start),
    }
}

/// The OxiLean command whose byte range holds the start of Lean's declaration, when it has a
/// name other than Lean's (a declaration found by name elsewhere, or not at all, while
/// another command covers this position): the `decl-name` expectation.
fn other_name_at(file: &FileElab, lean: &LeanDecl) -> Option<String> {
    let at = file
        .decls
        .iter()
        .filter(|d| {
            d.bytes.start <= lean.bytes.0 && lean.bytes.0 < d.bytes.end.max(d.bytes.start + 1)
        })
        .min_by_key(|d| d.bytes.end - d.bytes.start)?;
    let found = oxi_decl(file, lean);
    if found.is_some_and(|f| std::ptr::eq(f, at)) {
        return None;
    }
    if nameless(at) && lean.name.is_none() {
        return None;
    }
    let shown = at
        .name
        .as_deref()
        .map(oxilean_parse::lean_name::to_lean_string);
    match (&shown, &lean.name) {
        (Some(n), Some(full)) if full == n || full.ends_with(&format!(".{n}")) => None,
        (n, _) => Some(n.clone().unwrap_or_else(|| "<anonymous>".to_string())),
    }
}

/// A short, stable form of a diagnostic message (first line, at most 80 characters).
pub fn normalize_reason(message: &str) -> String {
    let first = message.lines().next().unwrap_or_default();
    first.chars().take(80).collect()
}

fn tag(goal: &GoalView) -> Option<String> {
    goal.user_name.clone()
}

fn compare_goals(
    lean: &[LeanGoal],
    oxi: &[GoalView],
    report: &mut Report,
    what: &str,
) -> Result<(), String> {
    if lean.len() != oxi.len() {
        return Err(format!("{what}: {} goals, Lean {}", oxi.len(), lean.len()));
    }
    for (i, (l, o)) in lean.iter().zip(oxi).enumerate() {
        if tag(o) != l.user_name {
            return Err(format!(
                "{what} goal {i}: case tag {:?}, Lean {:?}",
                tag(o),
                l.user_name
            ));
        }
        if o.hyp_names != l.hyp_names {
            return Err(format!(
                "{what} goal {i}: hypotheses {:?}, Lean {:?}",
                o.hyp_names, l.hyp_names
            ));
        }
        if o.printers_agree {
            report.targets_compared += 1;
            if o.target != l.target {
                return Err(format!(
                    "{what} goal {i}: target {:?}, Lean {:?}",
                    o.target, l.target
                ));
            }
            report.targets_equal += 1;
        } else {
            report.targets_skipped += 1;
        }
    }
    Ok(())
}

fn owns_reported_error(steps: &[&TraceStep]) -> bool {
    steps.iter().any(|s| s.reported_error())
}

fn compare_tactic(
    records: &Records,
    lean: &super::records::LeanTactic,
    trace: &DeclTrace,
    report: &mut Report,
) -> Outcome {
    let runs: Vec<&TraceStep> = trace.runs_of(&lean.path).collect();
    let any_unsupported = trace.steps.iter().any(|s| s.unsupported().is_some());
    if lean.runs.is_empty() {
        return if runs.is_empty() {
            Outcome::Equal
        } else {
            Outcome::Differs(format!("ran {} times, Lean did not run it", runs.len()))
        };
    }
    report.lean_runs += lean.runs.len();
    let Some(first) = runs.first() else {
        return if any_unsupported {
            Outcome::NotRunAfterUnsupported
        } else {
            Outcome::Differs("not run, Lean ran it".to_string())
        };
    };
    if let Some(name) = first.unsupported() {
        return Outcome::Unsupported(name.to_string());
    }
    if runs.len() != lean.runs.len() {
        return Outcome::Differs(format!("{} runs, Lean {}", runs.len(), lean.runs.len()));
    }
    let oxi_bytes = first.bytes.map(|b| (b.start, b.end));
    if oxi_bytes != Some(lean.bytes) {
        return Outcome::Differs(format!("range {:?}, Lean {:?}", oxi_bytes, lean.bytes));
    }
    for (k, (oxi, lean_id)) in runs.iter().zip(&lean.runs).enumerate() {
        let Some(lean_step) = records.step(*lean_id) else {
            return Outcome::Differs(format!("Lean step {lean_id} missing"));
        };
        if let Err(e) = compare_goals(
            &lean_step.goals_before,
            &oxi.goals_before,
            report,
            &format!("run {k} before"),
        ) {
            return Outcome::Differs(e);
        }
        if let Err(e) = compare_goals(
            &lean_step.goals_after,
            &oxi.goals_after,
            report,
            &format!("run {k} after"),
        ) {
            return Outcome::Differs(e);
        }
    }
    let oxi_error = owns_reported_error(&runs);
    if oxi_error != lean.error {
        return Outcome::Differs(format!("error flag {oxi_error}, Lean {}", lean.error));
    }
    Outcome::Equal
}

/// Lean's node kinds that hold a sequence and have no counterpart step of their own range (their
/// goals are those of the steps inside them): compared through the cursor gate, not here.
const STRUCTURAL: &[&str] = &[
    "Lean.Parser.Tactic.tacticSeq",
    "Lean.Parser.Tactic.tacticSeq1Indented",
    "Lean.Parser.Tactic.tacticSeqBracketed",
    "Lean.Parser.Term.byTactic",
    "Lean.cdot",
    "Lean.Parser.Tactic.case",
    "Lean.cdotTk",
];

/// The steps of `trace` that are not a written tactic's run or a block (the `by` token, parts,
/// headers, separators, `·` tokens excluded: they are compared with their tactic) compared with
/// Lean's canonical node of the same byte range in the declaration `decl_bytes` (the k-th
/// OxiLean step of a range with the k-th Lean node of it).
fn compare_new_nodes(
    fixture: &str,
    label: &str,
    records: &Records,
    decl_bytes: (usize, usize),
    trace: &DeclTrace,
    report: &mut Report,
) {
    // A written tactic's runs are compared with the tactic, never with a part: an `intro h` of
    // one pattern has a part of the tactic's own range, and in a tactic run on several goals
    // (`all_goals intro h`) the k-th part is Lean's k-th part node, not the k-th node of the
    // range (measured: `r3j_failed_run fr6`).
    let runs: std::collections::BTreeSet<usize> = records
        .tactics
        .iter()
        .flat_map(|t| t.runs.iter().copied())
        .collect();
    let mut lean: BTreeMap<(usize, usize), Vec<&super::records::LeanStep>> = BTreeMap::new();
    for s in &records.steps {
        let Some(r) = s.range else { continue };
        if s.canonical
            && !runs.contains(&s.id)
            && decl_bytes.0 <= r.0
            && r.0 < decl_bytes.1
            && !STRUCTURAL.contains(&s.kind.as_str())
        {
            lean.entry(r).or_default().push(s);
        }
    }
    let mut seen: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    // After a step that did not run or failed, OxiLean claims no goals (S2-04 of round 3): the
    // goals after such a node are not compared.
    let not_run = trace.after_not_run();
    for step in &trace.steps {
        if !matches!(
            step.kind,
            StepKind::ByToken
                | StepKind::Part
                | StepKind::AltHeader
                | StepKind::Separator
                | StepKind::CaseHeader
        ) {
            continue;
        }
        let Some(b) = step.bytes.map(|b| (b.start, b.end)) else {
            continue;
        };
        let k = seen.entry(b).or_insert(0);
        let n = *k;
        *k += 1;
        let what = format!("{fixture} {label} {:?} {:?} {b:?}", step.kind, step.text);
        let Some(l) = lean.get(&b).and_then(|v| v.get(n)) else {
            report
                .new_node_mismatches
                .push(format!("{what}: no Lean node of this range (#{n})"));
            continue;
        };
        // The target counts of the written tactics are kept apart.
        let mut scratch = Report::default();
        let after_known = !not_run.get(step.id).copied().unwrap_or(false);
        let compared = compare_goals(&l.goals_before, &step.goals_before, &mut scratch, "before")
            .and_then(|()| {
                if after_known {
                    compare_goals(&l.goals_after, &step.goals_after, &mut scratch, "after")
                } else {
                    Ok(())
                }
            });
        match compared {
            Ok(()) => {
                *report
                    .new_nodes_equal
                    .entry(format!("{:?}", step.kind))
                    .or_insert(0) += 1
            }
            Err(e) => report.new_node_mismatches.push(format!("{what}: {e}")),
        }
    }
}

fn check_loose_bvars(trace: &DeclTrace, report: &mut Report) {
    for step in &trace.steps {
        for g in step.goals_before.iter().chain(&step.goals_after) {
            if g.pretty.contains('#') {
                report.loose_bvar_goals.push(g.pretty.clone());
            }
        }
    }
}

/// Compares the OxiLean run `file` of fixture `fixture` with its records.
pub fn compare_fixture(fixture: &str, records: &Records, file: &FileElab, report: &mut Report) {
    report.kernel_sorry_errors += file
        .diagnostics
        .iter()
        .filter(|x| {
            matches!(&x.cause, DiagnosticCause::Kernel(KernelError::UnknownConstant(n))
                if *n == Name::str("sorry"))
        })
        .count();
    for d in &file.decls {
        if let Some(trace) = &d.trace {
            for step in &trace.steps {
                if let Some(name) = step.unsupported() {
                    if step.kind == StepKind::Tactic {
                        *report
                            .unsupported_steps
                            .entry(name.to_string())
                            .or_insert(0) += 1;
                    }
                }
            }
            check_loose_bvars(trace, report);
        }
    }
    for lean_decl in &records.decls {
        let label = decl_label(&lean_decl.name, lean_decl.cmd);
        let lean_tactics: Vec<_> = records
            .tactics
            .iter()
            .filter(|t| t.cmd == lean_decl.cmd)
            .collect();
        if let Some(other) = other_name_at(file, lean_decl) {
            report.decl_name_mismatches.push(format!(
                "{fixture} {label}: OxiLean's command here is {other}"
            ));
        }
        let oxi = oxi_decl(file, lean_decl);
        let trace = oxi.and_then(|d| d.trace.as_ref());
        let reason = match (oxi, trace) {
            (_, Some(_)) => None,
            (None, None) => Some("not parsed as a command".to_string()),
            (Some(d), None) => {
                let index = file.decls.iter().position(|x| std::ptr::eq(x, d));
                file.diagnostics
                    .iter()
                    .find(|x| x.decl == index)
                    .map(|x| normalize_reason(&x.message))
                    .or_else(|| {
                        (!lean_tactics.is_empty())
                            .then(|| format!("status {:?}, no trace", d.status))
                    })
            }
        };
        report.decls.push(DeclResult {
            fixture: fixture.to_string(),
            decl: label.clone(),
            elaborated: trace.is_some(),
            reason,
            has_tactics: !lean_tactics.is_empty(),
        });
        let index = oxi.and_then(|d| file.decls.iter().position(|x| std::ptr::eq(x, d)));
        compare_diagnostics(
            fixture, records, file, lean_decl, &label, oxi, index, report,
        );
        let Some(trace) = trace else { continue };
        compare_new_nodes(fixture, &label, records, lean_decl.bytes, trace, report);
        for lean in lean_tactics {
            let outcome = compare_tactic(records, lean, trace, report);
            report.tactics.push(TacticResult {
                fixture: fixture.to_string(),
                decl: label.clone(),
                path: lean.path.clone(),
                text: lean.text.lines().next().unwrap_or_default().to_string(),
                outcome,
            });
        }
        // `unsolved goals` at a whole `by` block, or at the broken sequence a block comment that
        // never ends leaves (`SeqKind::Unfinished`, its token step a `Separator` outside any
        // written tactic): Lean's message has no written tactic.
        let lean_block_errors = records
            .msgs
            .iter()
            .filter(|m| m.severity == "error" && m.unsolved_goals && m.tactic.is_none())
            .filter(|m| lean_decl.bytes.0 <= m.bytes.0 && m.bytes.1 <= lean_decl.bytes.1)
            .count();
        let oxi_block_errors = trace
            .steps
            .iter()
            .filter(|s| {
                (s.kind == StepKind::Block && s.parent.is_none())
                    || (s.kind == StepKind::Separator && !inside_written_tactic(trace, s))
            })
            .filter(|s| {
                s.error
                    .as_ref()
                    .is_some_and(|e| e.reported && e.kind.is_unsolved_goals())
            })
            .count();
        // After an unsupported step OxiLean does not know whether goals remain (the named
        // outcome stops the block without `unsolved goals`); the count is not compared then.
        let block_unknown = trace
            .steps
            .iter()
            .any(|s| s.error.as_ref().is_some_and(|e| e.kind.is_named_outcome()));
        if lean_block_errors != oxi_block_errors && block_unknown {
            report.tactics.push(TacticResult {
                fixture: fixture.to_string(),
                decl: label.clone(),
                path: Vec::new(),
                text: "<by block: unsolved goals>".to_string(),
                outcome: Outcome::NotRunAfterUnsupported,
            });
        } else if lean_block_errors != oxi_block_errors {
            report.tactics.push(TacticResult {
                fixture: fixture.to_string(),
                decl: label.clone(),
                path: Vec::new(),
                text: "<by block: unsolved goals>".to_string(),
                outcome: Outcome::Differs(format!(
                    "{oxi_block_errors} block-level unsolved-goals errors, Lean {lean_block_errors}"
                )),
            });
        }
    }
}

/// Whether `step` is nested in the run of a written tactic.
fn inside_written_tactic(trace: &DeclTrace, step: &TraceStep) -> bool {
    let mut parent = step.parent;
    while let Some(p) = parent {
        let Some(s) = trace.steps.get(p) else {
            return false;
        };
        if s.kind == StepKind::Tactic {
            return true;
        }
        parent = s.parent;
    }
    false
}

/// Compares the diagnostics of one declaration with Lean's messages, when OxiLean elaborated it
/// (kernel-checked, admitted, or its `by` blocks ran): errors and warnings by severity and byte
/// range. OxiLean's `Unverified` diagnostic is the one extra: exactly one on a declaration
/// admitted for a tactic proof without a term, counted. Also compares the selection range.
#[allow(clippy::too_many_arguments)]
fn compare_diagnostics(
    fixture: &str,
    records: &Records,
    file: &FileElab,
    lean_decl: &super::records::LeanDecl,
    label: &str,
    oxi: Option<&DeclElab>,
    index: Option<usize>,
    report: &mut Report,
) {
    let lean_errors = records
        .msgs
        .iter()
        .filter(|m| m.severity == "error")
        .filter(|m| lean_decl.bytes.0 <= m.bytes.0 && m.bytes.1 <= lean_decl.bytes.1)
        .count();
    report.lean_errors_not_compared += lean_errors;
    let Some(d) = oxi else {
        report.diag_not_compared += 1;
        return;
    };
    let elaborated =
        matches!(d.status, DeclStatus::Checked | DeclStatus::Admitted(_)) || d.trace.is_some();
    if !elaborated {
        report.diag_not_compared += 1;
        return;
    }
    // Declared after a failed term: compared only where Lean reports an error at the same
    // range (a real error); otherwise OxiLean failed on what Lean elaborates.
    if let DeclStatus::Admitted(r) = d.status {
        if r.elab_error {
            let ours = file.diagnostics.iter().find(|x| {
                x.decl == index
                    && x.severity == Severity::Error
                    && matches!(x.cause, DiagnosticCause::Elaboration(_))
            });
            let lean_has = ours.is_some_and(|o| {
                records
                    .msgs
                    .iter()
                    .any(|m| m.severity == "error" && m.bytes == (o.bytes.start, o.bytes.end))
            });
            if !lean_has {
                report.diag_not_compared += 1;
                report.elab_error_not_compared.push((
                    fixture.to_string(),
                    label.to_string(),
                    ours.map(|o| normalize_reason(&o.message))
                        .unwrap_or_default(),
                ));
                return;
            }
        }
    }
    report.diag_compared += 1;
    report.lean_errors_not_compared -= lean_errors;
    report.lean_errors_compared += lean_errors;
    if let DeclStatus::Admitted(r) = d.status {
        report
            .admitted
            .push((fixture.to_string(), label.to_string(), r));
    }
    let mut lean: Vec<(String, (usize, usize))> = records
        .msgs
        .iter()
        .filter(|m| m.severity == "error" || m.severity == "warning")
        .filter(|m| lean_decl.bytes.0 <= m.bytes.0 && m.bytes.1 <= lean_decl.bytes.1)
        .map(|m| (m.severity.clone(), m.bytes))
        .collect();
    let severity = |x: &FrontendDiagnostic| match x.severity {
        Severity::Error => "error".to_string(),
        Severity::Warning => "warning".to_string(),
        _ => "other".to_string(),
    };
    let ours: Vec<&FrontendDiagnostic> = file
        .diagnostics
        .iter()
        .filter(|x| x.decl == index)
        .collect();
    let unverified = ours
        .iter()
        .filter(|x| matches!(x.cause, DiagnosticCause::Unverified(_)))
        .count();
    report.unverified_diagnostics += unverified;
    let expected_unverified = match d.status {
        DeclStatus::Admitted(r) if r.without_term => 1,
        _ => 0,
    };
    let mut oxi_msgs: Vec<(String, (usize, usize))> = ours
        .iter()
        .filter(|x| !matches!(x.cause, DiagnosticCause::Unverified(_)))
        .map(|x| (severity(x), (x.bytes.start, x.bytes.end)))
        .collect();
    lean.sort();
    oxi_msgs.sort();
    if lean != oxi_msgs || unverified != expected_unverified {
        let texts: Vec<String> = ours.iter().map(|x| normalize_reason(&x.message)).collect();
        report.diag_mismatches.push(format!(
            "{fixture} {label}: {oxi_msgs:?} (+{unverified} unverified, expected {expected_unverified}) {texts:?}, Lean {lean:?}"
        ));
    }
    if let (Some(sel), Some(ours)) = (lean_decl.selection, d.name_bytes) {
        report.selection_compared += 1;
        if sel != (ours.start, ours.end) {
            report.selection_mismatches.push(format!(
                "{fixture} {label}: name range {:?}, Lean {sel:?}",
                (ours.start, ours.end)
            ));
        }
    }
}
