//! The proof DAG of a declaration, built from its traced tactic steps.
//!
//! # Lineage (the definition the gates check)
//!
//! Every goal has a stable key (`oxilean_elab::tactic::trace::GoalKey`): the written path and
//! run of the step that created it, its index, and its origin (a `by` block's starting goal, or
//! a step's result).
//!
//! - The **creator** of a key with origin `Step` is the step with that written path and run
//!   (a written tactic's run, or one of its headers) whose goals after hold the key and whose
//!   goals before do not (a step that only passes the goal on did not make it: the header of
//!   `next hq =>` works on the goal its `next` renamed, and keeps it when the body fails); when
//!   several do (a `case` step and its `case … =>` header share path and run), the innermost
//!   (the latest started). When none holds it (the goal was consumed inside the same step), the
//!   `Tactic` step with that path and run. The creator of a key with origin `Part(k)` is part
//!   `k` of that run; of a key with origin `Block`, the `by` block step with that entry path
//!   and run.
//! - A step **works on** its focused goal (the first goal before it) and on every goal before
//!   it that is gone after it (closed or replaced). A bullet's `·` token works on its focused
//!   goal only: the other goals are set aside, not closed.
//! - A step **produced** the goals (before or after it) whose creator it is.
//! - The lineage **parent** of a step is the nearest step enclosing it (in the step nesting)
//!   that works on its focused goal, when there is one: the bullet for the steps inside `· …`,
//!   the header for the tactics of a `case` or an alternative, the `by` token for the first
//!   tactic of a block, the written tactic for its first part. Otherwise it is the creator of
//!   the focused goal. So the steps inside a bullet are below the bullet in both nestings, as
//!   in Lean's info tree. A top-level `by` block is a root. A `by` block nested in a term
//!   (`have h : p := by …`, `exact ⟨by …⟩`) hangs under the creator of the goal its own goal
//!   came from (the goal's `parent` key).
//! - A step that is not a root and has no parent is an **orphan**: it ran on no goal
//!   ([`OrphanReason::NoGoal`]), or no step created its focused goal
//!   ([`OrphanReason::CreatorUnknown`]).
//! - **Edges**: one per goal a step works on, from the nearest enclosing step that works on
//!   that goal ([`EdgeKind::Focus`]), else from its creator when that is another step
//!   ([`EdgeKind::Created`]); for a nested block, one from the creator of the goal it came
//!   from.
//!
//! # Goals that are gone
//!
//! A goal before a step that is not after it (and is not the parent of a goal after it) is
//! gone, for one of four reasons, read in this order:
//! - `admitted` / `sorry`: it, or a goal descending from it, was admitted while a step of the
//!   step's syntactic subtree (the step and the steps nested in it) was the innermost open step
//!   ([`TraceStep::admitted`]): by Lean's error recovery after a reported error (`admitted`),
//!   else by the user's `sorry` / `admit` (`sorry`);
//! - `set_aside`: a step after the subtree works on it again (it is still open: the other goals
//!   at a `·`, a `case` header, a focusing combinator);
//! - `closed`: otherwise.
//!
//! # Completion
//!
//! A step is complete when it has no error, no step nested in it has a reported error (an
//! error caught by `first`, `try`, `repeat` or `any_goals` does not count), and every goal it
//! produced is solved. A goal is solved when a complete step other than its creator works on it
//! and closes it (the goal is before that step and not after it).

use super::diff::goal_diff_through;
use super::faults::{self, AnalysisFault};
use crate::convert;
use crate::protocol::ChangeKind;
use crate::protocol::{
    Diagnostic, Edge, EdgeKind, GoalDiff, Node, NodeKind, Orphan, OrphanReason, ProofDag,
};
use oxilean_elab::tactic::trace::{
    AdmissionCause, DeclTrace, GoalKey, GoalOrigin, StepKind, TraceStep,
};
use oxilean_parse::PositionMap;
use std::collections::{BTreeMap, BTreeSet};

fn node_kind(kind: StepKind) -> NodeKind {
    match kind {
        StepKind::Block => NodeKind::Block,
        StepKind::ByToken => NodeKind::ByToken,
        StepKind::Tactic => NodeKind::Tactic,
        StepKind::FocusDot => NodeKind::FocusDot,
        StepKind::CaseHeader => NodeKind::CaseHeader,
        StepKind::AltHeader => NodeKind::AltHeader,
        StepKind::Part => NodeKind::Part,
        StepKind::Separator => NodeKind::Separator,
    }
}

fn holds(goals: &[oxilean_elab::tactic::trace::GoalView], key: &GoalKey) -> bool {
    goals.iter().any(|g| &g.key == key)
}

/// The creator of `key` among `steps` (see the module documentation).
pub fn creator(steps: &[TraceStep], key: &GoalKey) -> Option<usize> {
    let same_source = |s: &&TraceStep| {
        s.path.as_deref() == Some(key.step.as_slice())
            && s.run == key.run
            && match key.origin {
                GoalOrigin::Block => s.kind == StepKind::Block,
                GoalOrigin::Step => matches!(
                    s.kind,
                    StepKind::Tactic
                        | StepKind::FocusDot
                        | StepKind::CaseHeader
                        | StepKind::AltHeader
                ),
                GoalOrigin::Part(k) => s.kind == StepKind::Part && s.part == Some(k),
            }
    };
    if matches!(key.origin, GoalOrigin::Block | GoalOrigin::Part(_)) {
        return steps.iter().filter(same_source).map(|s| s.id).next();
    }
    let holding = steps
        .iter()
        .filter(same_source)
        .filter(|s| holds(&s.goals_after, key) && !holds(&s.goals_before, key))
        .map(|s| s.id)
        .max();
    holding.or_else(|| {
        steps
            .iter()
            .filter(same_source)
            .filter(|s| s.kind == StepKind::Tactic)
            .map(|s| s.id)
            .min()
    })
}

/// The keys a step works on: its focused goal, then every goal before it that is gone after it.
fn works_on(step: &TraceStep) -> Vec<GoalKey> {
    let mut out: Vec<GoalKey> = Vec::new();
    if let Some(focus) = step
        .focus_before
        .clone()
        .or_else(|| step.goals_before.first().map(|g| g.key.clone()))
    {
        out.push(focus);
    }
    if step.kind == StepKind::FocusDot {
        return out;
    }
    for g in &step.goals_before {
        if !holds(&step.goals_after, &g.key) && !out.contains(&g.key) {
            out.push(g.key.clone());
        }
    }
    out
}

/// The lineage parent (or why there is none) of every step, and the edges.
struct Lineage {
    parent: Vec<Option<usize>>,
    orphan: Vec<Option<OrphanReason>>,
    edges: Vec<Edge>,
}

/// The nearest step enclosing step `i` (in the step nesting) that works on `key`.
fn enclosing_worker(
    steps: &[TraceStep],
    worked: &[Vec<GoalKey>],
    i: usize,
    key: &GoalKey,
) -> Option<usize> {
    let mut at = steps[i].parent.filter(|&p| p < steps.len());
    while let Some(a) = at {
        if worked[a].contains(key) {
            return Some(a);
        }
        at = steps[a].parent.filter(|&p| p < steps.len());
    }
    None
}

fn lineage(trace: &DeclTrace, creators: &BTreeMap<GoalKey, Option<usize>>) -> Lineage {
    let steps = &trace.steps;
    let creator_of = |k: &GoalKey| creators.get(k).copied().flatten();
    let worked: Vec<Vec<GoalKey>> = steps.iter().map(works_on).collect();
    let mut parent = vec![None; steps.len()];
    let mut orphan = vec![None; steps.len()];
    let mut edges = Vec::new();
    for (i, s) in steps.iter().enumerate() {
        if faults::active(AnalysisFault::ParentFromSyntax) {
            parent[i] = s.parent;
            continue;
        }
        if s.kind == StepKind::Block {
            if s.parent.is_none() {
                continue;
            }
            let came_from = s.goals_before.first().and_then(|g| g.parent.clone());
            match came_from.as_ref().and_then(creator_of).filter(|&c| c < i) {
                Some(c) => {
                    parent[i] = Some(c);
                    if let Some(k) = came_from {
                        edges.push(Edge {
                            from: c,
                            to: i,
                            goal: k.to_string(),
                            kind: EdgeKind::Created,
                        });
                    }
                }
                None => orphan[i] = Some(OrphanReason::CreatorUnknown),
            }
            continue;
        }
        let source = |k: &GoalKey| -> Option<(usize, EdgeKind)> {
            let focus_rule = !faults::active(AnalysisFault::BulletChildrenAsSiblings);
            match enclosing_worker(steps, &worked, i, k).filter(|_| focus_rule) {
                Some(a) => Some((a, EdgeKind::Focus)),
                None => creator_of(k)
                    .filter(|&c| c != i)
                    .map(|c| (c, EdgeKind::Created)),
            }
        };
        match worked[i].first() {
            None => orphan[i] = Some(OrphanReason::NoGoal),
            Some(focus) => match source(focus) {
                Some((c, _)) => parent[i] = Some(c),
                None => orphan[i] = Some(OrphanReason::CreatorUnknown),
            },
        }
        for k in &worked[i] {
            if let Some((c, kind)) = source(k) {
                edges.push(Edge {
                    from: c,
                    to: i,
                    goal: k.to_string(),
                    kind,
                });
            }
        }
    }
    Lineage {
        parent,
        orphan,
        edges,
    }
}

/// Completion of every step (see the module documentation).
fn completion(trace: &DeclTrace, creators: &BTreeMap<GoalKey, Option<usize>>) -> Vec<bool> {
    let steps = &trace.steps;
    let n = steps.len();
    // A reported error in the step or a step nested in it.
    let mut reported_inside = vec![false; n];
    for i in (0..n).rev() {
        if steps[i].reported_error() {
            reported_inside[i] = true;
        }
        if reported_inside[i] {
            if let Some(p) = steps[i].parent.filter(|&p| p < n) {
                reported_inside[p] = true;
            }
        }
    }
    // Consumers of each key: steps (not the creator) that close it without an error.
    let mut closers: BTreeMap<&GoalKey, Vec<usize>> = BTreeMap::new();
    for s in steps {
        // A bullet's `·` token sets the other goals aside; it closes nothing.
        if s.error.is_some() || s.kind == StepKind::FocusDot {
            continue;
        }
        for g in &s.goals_before {
            if !holds(&s.goals_after, &g.key)
                && creators.get(&g.key).copied().flatten() != Some(s.id)
            {
                closers.entry(&g.key).or_default().push(s.id);
            }
        }
    }
    let mut produced: Vec<Vec<&GoalKey>> = vec![Vec::new(); n];
    for (k, c) in creators {
        if let Some(c) = c.filter(|&c| c < n) {
            produced[c].push(k);
        }
    }
    let mut complete = vec![false; n];
    for i in (0..n).rev() {
        if steps[i].error.is_some() || reported_inside[i] {
            continue;
        }
        complete[i] = produced[i].iter().all(|k| {
            closers
                .get(k)
                .is_some_and(|cs| cs.iter().any(|&c| c > i && complete[c]))
        });
    }
    complete
}

/// The last step of the syntactic subtree of every step (ids are a pre-order of the nesting).
pub fn subtree_ends(steps: &[TraceStep]) -> Vec<usize> {
    let mut end: Vec<usize> = (0..steps.len()).collect();
    for i in (0..steps.len()).rev() {
        if let Some(p) = steps[i].parent.filter(|&p| p < i) {
            end[p] = end[p].max(end[i]);
        }
    }
    end
}

/// Why goal `key` (a goal before step `i` that is gone after it) is gone (see the module
/// documentation, "Goals that are gone"). `parents` maps every goal key of the declaration to
/// its parent key.
fn gone_kind(
    steps: &[TraceStep],
    ends: &[usize],
    parents: &BTreeMap<String, String>,
    i: usize,
    key: &str,
) -> ChangeKind {
    let end = ends.get(i).copied().unwrap_or(i);
    let descends = |admitted: &GoalKey| {
        let mut at = Some(admitted.to_string());
        let mut hops = 0;
        while let Some(k) = at {
            if k == key {
                return true;
            }
            hops += 1;
            if hops > parents.len() + 1 {
                return false;
            }
            at = parents.get(&k).cloned();
        }
        false
    };
    let mut sorry = false;
    for s in steps.iter().take(end + 1).skip(i) {
        for a in s.admitted.iter().filter(|a| descends(&a.key)) {
            match a.by {
                AdmissionCause::Error => return ChangeKind::Admitted,
                AdmissionCause::Sorry => sorry = true,
            }
        }
    }
    if sorry {
        return ChangeKind::Sorry;
    }
    let again = steps
        .iter()
        .skip(end + 1)
        .any(|s| s.goals_before.iter().any(|g| g.key.to_string() == key));
    if again {
        ChangeKind::SetAside
    } else {
        ChangeKind::Closed
    }
}

/// The proof DAG of `trace`. `diagnostics` are the declaration's diagnostics (their `tactic`
/// part names the step they belong to).
pub fn build_dag(map: &PositionMap, trace: &DeclTrace, diagnostics: &[Diagnostic]) -> ProofDag {
    let steps = &trace.steps;
    let mut creators: BTreeMap<GoalKey, Option<usize>> = BTreeMap::new();
    for s in steps {
        for g in s.goals_before.iter().chain(&s.goals_after) {
            creators
                .entry(g.key.clone())
                .or_insert_with(|| creator(steps, &g.key));
            if let Some(p) = &g.parent {
                creators
                    .entry(p.clone())
                    .or_insert_with(|| creator(steps, p));
            }
        }
    }
    let lin = lineage(trace, &creators);
    let complete = completion(trace, &creators);
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); steps.len()];
    let mut step_children: Vec<Vec<usize>> = vec![Vec::new(); steps.len()];
    for (i, s) in steps.iter().enumerate() {
        if let Some(p) = lin.parent[i].filter(|&p| p < steps.len()) {
            children[p].push(i);
        }
        if let Some(p) = s.parent.filter(|&p| p < steps.len()) {
            step_children[p].push(i);
        }
    }
    let mut depth = vec![0usize; steps.len()];
    for i in 0..steps.len() {
        if let Some(p) = lin.parent[i].filter(|&p| p < i) {
            depth[i] = depth[p] + 1;
        }
    }
    let mut produced: Vec<BTreeSet<String>> = vec![BTreeSet::new(); steps.len()];
    for (k, c) in &creators {
        if let Some(c) = c.filter(|&c| c < steps.len()) {
            produced[c].insert(k.to_string());
        }
    }
    // The parent of every goal of the declaration, for the goals made inside a step.
    let mut parents: BTreeMap<String, String> = BTreeMap::new();
    for s in steps {
        for g in s.goals_before.iter().chain(&s.goals_after) {
            if let Some(p) = &g.parent {
                parents.insert(g.key.to_string(), p.to_string());
            }
        }
    }
    let parent_of = |k: &str| parents.get(k).cloned();
    let ends = subtree_ends(steps);
    let not_run = trace.after_not_run();
    let nodes = steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let before = convert::goals(&s.goals_before);
            let after_not_run = not_run.get(i).copied().unwrap_or(false);
            let after = if after_not_run {
                Vec::new()
            } else {
                convert::goals(&s.goals_after)
            };
            Node {
                id: i,
                kind: node_kind(s.kind),
                name: s.name.clone(),
                text: s.text.clone(),
                path: s.path.clone(),
                run: s.run,
                range: convert::range(map, convert::step_bytes(map, s)),
                parent: lin.parent[i],
                children: children[i].clone(),
                depth: depth[i],
                step_parent: s.parent,
                step_children: step_children[i].clone(),
                focus: s.focus_before.as_ref().map(|k| k.to_string()),
                works_on: works_on(s).iter().map(|k| k.to_string()).collect(),
                produced: produced[i].iter().cloned().collect(),
                diff: if after_not_run {
                    GoalDiff::default()
                } else {
                    goal_diff_through(&before, &after, &parent_of, &|k| {
                        gone_kind(steps, &ends, &parents, i, k)
                    })
                },
                goals_before: before,
                goals_after: after,
                after_not_run,
                is_complete: complete[i],
                error: s.error.as_ref().map(|e| convert::step_error(e, &s.name)),
                unsupported: s.unsupported().map(str::to_string),
                diagnostics: diagnostics
                    .iter()
                    .filter(|d| d.tactic.as_ref().is_some_and(|t| t.node == i))
                    .cloned()
                    .collect(),
                elapsed_us: convert::micros(s.elapsed),
            }
        })
        .collect();
    let roots = steps
        .iter()
        .filter(|s| s.kind == StepKind::Block && s.parent.is_none())
        .map(|s| s.id)
        .collect();
    let orphans = lin
        .orphan
        .iter()
        .enumerate()
        .filter_map(|(i, o)| o.map(|why| Orphan { node: i, why }))
        .collect();
    ProofDag {
        decl: trace.decl.clone(),
        nodes,
        roots,
        edges: lin.edges,
        orphans,
    }
}
