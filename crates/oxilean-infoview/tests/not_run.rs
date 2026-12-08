//! No goals after a step OxiLean did not run or that failed (S2-04 of round 3, the
//! orchestrator's decision): on every step fixture, at every character position,
//!
//! - `stop-path`: every node that stopped (an unsupported tactic, a step OxiLean could not
//!   check, a reported failure other than "unsolved goals") has `after_not_run`, and so has every
//!   enclosing node (step nesting) up to the recovery point, and so has its last part (where it
//!   stopped): a node holding a `·` token, or the
//!   node above a `by` block, a `case` / `next` header or a `cases` alternative header; the
//!   recovery point itself does not. The `by` token of a marked block has it too. Recomputed
//!   here from the protocol DAG, independently of the elaborator's `DeclTrace::after_not_run`;
//! - `no-after-goals`: a node with `after_not_run` has no goals after it and no goal diff;
//! - `no-goals-shown`: at no position does the snapshot show the goals after such a node: when
//!   any node the cursor selects is the After side of one, the snapshot shows no goals (the
//!   goals of the other runs of a step alone would be a part of the state shown as the whole).
//!
//! - `positions-after-stop`: independently of which node the cursor selects, at every position
//!   from the end of a stopped node to the end of the outermost node of its stop path (the later
//!   steps of the stopped block, which did not run), the snapshot shows no goals. Inside the
//!   stopped node (before its end) its goals before stay shown, as in Lean; at its end, a step
//!   inside it that ran and ends there shows its own goals after (the innermost step).
//!
//! The planted checks: `planted_fault_is_caught` clears `after_not_run` on one stopped node of
//! `r3i_not_run` and requires `stop-path` to catch it; `planted_no_stopped_inside_is_caught`
//! plants `AnalysisFault::NoStoppedInside` (the cursor on a later step inside a stopped `case`
//! body shows the goals after the whole `case`) and requires `positions-after-stop` to catch it.

mod common;

use common::{elaborate, fixture_names, source};
use oxilean_infoview::dag::{with_fault, AnalysisFault};
use oxilean_infoview::protocol::{
    Node, NodeKind, Position, ProofDag, ProofState, Side, StepErrorKind,
};
use oxilean_infoview::snapshot_at;

fn stopped(n: &Node) -> bool {
    n.unsupported.is_some()
        || n.error.as_ref().is_some_and(|e| match e.kind {
            StepErrorKind::Unsupported { .. } => true,
            StepErrorKind::UnsolvedGoals => false,
            _ => e.reported,
        })
}

/// The nodes whose goals after are not known, recomputed from the DAG.
fn expected_not_run(dag: &ProofDag) -> Vec<bool> {
    let n = dag.nodes.len();
    let mut marked = vec![false; n];
    let holds_dot = |id: usize| {
        dag.nodes
            .iter()
            .any(|c| c.step_parent == Some(id) && c.kind == NodeKind::FocusDot)
    };
    for s in dag.nodes.iter().filter(|s| stopped(s)) {
        let mut child = s.id;
        marked[child] = true;
        // The last part of the stopped step (where it stopped) has the step's goals after.
        if let Some(last) = dag
            .nodes
            .iter()
            .filter(|c| c.step_parent == Some(s.id) && c.kind == NodeKind::Part)
            .map(|c| c.id)
            .max()
        {
            marked[last] = true;
        }
        while let Some(parent) = dag.nodes[child].step_parent.filter(|&p| p < n) {
            let boundary = matches!(
                dag.nodes[child].kind,
                NodeKind::Block | NodeKind::CaseHeader | NodeKind::AltHeader
            ) || holds_dot(parent);
            if boundary || marked[parent] {
                break;
            }
            marked[parent] = true;
            child = parent;
        }
    }
    // The `by` token of a marked block shows the goals the block ends with: not known either.
    for s in &dag.nodes {
        if s.kind == NodeKind::ByToken && s.step_parent.is_some_and(|p| p < n && marked[p]) {
            marked[s.id] = true;
        }
    }
    marked
}

fn violations_of(dag: &ProofDag, expected: &[bool], what: &str) -> Vec<String> {
    let mut out = Vec::new();
    for node in &dag.nodes {
        if node.after_not_run != expected[node.id] {
            out.push(format!(
                "stop-path: {what} node {} `{}`: after_not_run {} (expected {})",
                node.id, node.name, node.after_not_run, expected[node.id]
            ));
        }
        if node.after_not_run && (!node.goals_after.is_empty() || !node.diff.goals.is_empty()) {
            out.push(format!(
                "no-after-goals: {what} node {} `{}` has goals after it",
                node.id, node.name
            ));
        }
    }
    out
}

/// The byte regions `[from, to]` where no goal may be shown: for each stopped node, from its end
/// to the end of the outermost marked node of its stop path.
fn stop_regions(dag: &ProofDag) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for s in dag.nodes.iter().filter(|s| stopped(s)) {
        let mut top = s.id;
        while let Some(p) = dag.nodes[top]
            .step_parent
            .filter(|&p| p < dag.nodes.len() && dag.nodes[p].after_not_run)
        {
            top = p;
        }
        let (Some(start), Some(end)) = (s.range.end.byte, dag.nodes[top].range.end.byte) else {
            continue;
        };
        // An inner step that ran and ends where the stopped node ends (a block cut short after
        // its last step) shows its own goals after there: the innermost step, as in Lean.
        let descends = |mut d: usize| {
            while let Some(p) = dag.nodes[d].step_parent.filter(|&p| p < dag.nodes.len()) {
                if p == s.id {
                    return true;
                }
                d = p;
            }
            false
        };
        let inner_ends_here = dag
            .nodes
            .iter()
            .any(|d| !d.after_not_run && d.range.end.byte == Some(start) && descends(d.id));
        let start = if inner_ends_here { start + 1 } else { start };
        out.push((start, end, s.name.clone()));
    }
    out
}

/// `positions-after-stop` on the fixture `name` (elaborated as `file`): the violations, and the
/// number of positions checked.
fn positions_after_stop(
    name: &str,
    src: &str,
    file: &oxilean_elab::frontend::FileElab,
) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut checked = 0usize;
    let mut seen = std::collections::BTreeSet::new();
    for (p, _) in src.char_indices() {
        let snap = snapshot_at(file, Position::new(0, 0, Some(p)));
        let Some(block) = &snap.block else { continue };
        let ProofState::Traced { dag, .. } = &block.proof else {
            continue;
        };
        if !seen.insert(block.decl) {
            continue;
        }
        for (start, end, step) in stop_regions(dag) {
            for q in start..=end.min(src.len()) {
                if !src.is_char_boundary(q) {
                    continue;
                }
                let at = snapshot_at(file, Position::new(0, 0, Some(q)));
                if at.block.as_ref().map(|b| b.decl) != Some(block.decl) {
                    continue;
                }
                checked += 1;
                let goals = match at.block.as_ref().map(|b| &b.proof) {
                    Some(ProofState::Traced { current, .. }) => current.goals.len(),
                    _ => 0,
                };
                if goals > 0 {
                    out.push(format!(
                        "positions-after-stop: {name} byte {q}: {goals} goals after the stopped `{step}` (ending at byte {start})"
                    ));
                }
            }
        }
    }
    (out, checked)
}

#[test]
fn no_goal_at_any_position_after_a_stopped_step() {
    let mut violations = Vec::new();
    let mut checked = 0usize;
    for name in fixture_names() {
        let src = source(&name);
        let file = elaborate(&src);
        let (v, n) = positions_after_stop(&name, &src, &file);
        violations.extend(v);
        checked += n;
    }
    assert!(
        violations.is_empty(),
        "{} violations ({checked} positions checked):\n{}",
        violations.len(),
        violations
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(checked > 0, "no position after a stopped step was checked");
}

#[test]
fn planted_no_stopped_inside_is_caught() {
    let src = source("r3i_not_run");
    let file = elaborate(&src);
    let (clean, _) = positions_after_stop("r3i_not_run", &src, &file);
    assert!(clean.is_empty(), "{clean:?}");
    let (planted, _) = with_fault(AnalysisFault::NoStoppedInside, || {
        positions_after_stop("r3i_not_run", &src, &file)
    });
    assert!(!planted.is_empty(), "the planted fault was not caught");
}

#[test]
fn no_goals_after_a_step_that_did_not_run() {
    let mut violations = Vec::new();
    let mut stops = 0usize;
    let mut positions = 0usize;
    for name in fixture_names() {
        let src = source(&name);
        let file = elaborate(&src);
        let mut seen_decls = std::collections::BTreeSet::new();
        for (p, _) in src.char_indices() {
            let snap = snapshot_at(&file, Position::new(0, 0, Some(p)));
            let Some(block) = &snap.block else {
                continue;
            };
            let ProofState::Traced { dag, current } = &block.proof else {
                continue;
            };
            if seen_decls.insert(block.decl) {
                let expected = expected_not_run(dag);
                stops += dag.nodes.iter().filter(|n| stopped(n)).count();
                violations.extend(violations_of(dag, &expected, &name));
            }
            let any_not_run = current.shown.iter().any(|s| {
                s.side == Side::After && dag.nodes.get(s.node).is_some_and(|n| n.after_not_run)
            });
            if any_not_run {
                positions += 1;
                if !current.goals.is_empty() {
                    violations.push(format!(
                        "no-goals-shown: {name} byte {p}: {} goals after a step that did not run",
                        current.goals.len()
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "{} violations:\n{}",
        violations.len(),
        violations.join("\n")
    );
    // The fixtures have stopped steps and positions after them (the gate is not vacuous).
    assert!(
        stops > 0 && positions > 0,
        "stops {stops}, positions {positions}"
    );
}

#[test]
fn planted_fault_is_caught() {
    let src = source("r3i_not_run");
    let file = elaborate(&src);
    let mut caught = false;
    for (p, _) in src.char_indices() {
        let snap = snapshot_at(&file, Position::new(0, 0, Some(p)));
        let Some(block) = &snap.block else { continue };
        let ProofState::Traced { dag, .. } = &block.proof else {
            continue;
        };
        let Some(stop) = dag.nodes.iter().find(|n| stopped(n)) else {
            continue;
        };
        let mut planted = dag.clone();
        // The fault: the stopped node is said to have known goals after it.
        planted.nodes[stop.id].after_not_run = false;
        let expected = expected_not_run(&planted);
        caught = violations_of(&planted, &expected, "planted")
            .iter()
            .any(|v| v.starts_with("stop-path"));
        break;
    }
    assert!(caught, "the planted fault was not caught");
}
