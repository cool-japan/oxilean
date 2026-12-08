//! Goal diffs: what a step changed, per goal and per hypothesis, computed once here so that no
//! client has to.
//!
//! The rules, by goal key:
//! - a goal after with the key of a goal before is `unchanged` (the same goal; its hypotheses
//!   and target are compared anyway, and a changed case tag is reported);
//! - a goal after whose `parent` is a goal before is `changed` from that goal (a step that
//!   splits one goal into several, like `constructor`, gives several `changed` goals with the
//!   same goal before); the parent is followed through the goals made inside the step (the
//!   goals between the parts of `intro a b c` or `rw [r₁, r₂]`) until a goal before is reached;
//! - a goal after with neither is `added`;
//! - a goal before that is neither kept nor the parent of a goal after is gone: the caller says
//!   why (`closed`, `set_aside`, `admitted`, `sorry`; see [`ChangeKind`] and the proof DAG's
//!   builder); without a trace ([`goal_diff`]) it is `removed`.
//!
//! Hypotheses are compared by name, one entry per name (the grouped lines `p q r : Prop` are
//! ungrouped first): `added`, `removed`, or `changed` (same name, other type or value).

use super::faults::{self, AnalysisFault};
use crate::protocol::{ChangeKind, Goal, GoalChange, GoalDiff, HypChange, TagChange, TextChange};

/// One hypothesis, ungrouped: name, type and value.
fn flat_hyps(goal: &Goal) -> Vec<(String, String, Option<String>)> {
    goal.hyps
        .iter()
        .flat_map(|h| {
            h.names
                .iter()
                .map(move |n| (n.clone(), h.ty.clone(), h.value.clone()))
        })
        .collect()
}

fn shown_type(ty: &str, value: &Option<String>) -> String {
    match value {
        Some(v) => format!("{ty} := {v}"),
        None => ty.to_string(),
    }
}

/// The hypothesis changes from `before` to `after`, by name, in the order of `after` (added and
/// changed) followed by the removed ones in the order of `before`.
pub fn hyp_changes(before: &Goal, after: &Goal) -> Vec<HypChange> {
    if faults::active(AnalysisFault::DiffWithoutHyps) {
        return Vec::new();
    }
    let old = flat_hyps(before);
    let new = flat_hyps(after);
    let mut out = Vec::new();
    for (name, ty, value) in &new {
        let shown = shown_type(ty, value);
        match old.iter().find(|(n, _, _)| n == name) {
            None => out.push(HypChange {
                name: name.clone(),
                change: ChangeKind::Added,
                before: None,
                after: Some(shown),
            }),
            Some((_, old_ty, old_value)) => {
                let old_shown = shown_type(old_ty, old_value);
                if old_shown != shown {
                    out.push(HypChange {
                        name: name.clone(),
                        change: ChangeKind::Changed,
                        before: Some(old_shown),
                        after: Some(shown),
                    });
                }
            }
        }
    }
    for (name, ty, value) in &old {
        if !new.iter().any(|(n, _, _)| n == name) {
            out.push(HypChange {
                name: name.clone(),
                change: ChangeKind::Removed,
                before: Some(shown_type(ty, value)),
                after: None,
            });
        }
    }
    out
}

fn compare(change: ChangeKind, (bi, b): (usize, &Goal), (ai, a): (usize, &Goal)) -> GoalChange {
    GoalChange {
        change,
        before: Some(b.key.clone()),
        after: Some(a.key.clone()),
        before_index: Some(bi),
        after_index: Some(ai),
        hyps: hyp_changes(b, a),
        target: (b.target != a.target).then(|| TextChange {
            before: b.target.clone(),
            after: a.target.clone(),
        }),
        user_name: (b.user_name != a.user_name).then(|| TagChange {
            before: b.user_name.clone(),
            after: a.user_name.clone(),
        }),
    }
}

/// The diff from `before` to `after` (see the module documentation), with no goals made inside
/// the step; a goal that is gone is `removed` (without a trace nothing tells why).
pub fn goal_diff(before: &[Goal], after: &[Goal]) -> GoalDiff {
    goal_diff_through(before, after, &|_| None, &|_| ChangeKind::Removed)
}

/// The diff from `before` to `after`; `parent_of(key)` gives the parent of a goal made inside
/// the step (followed until a goal before is reached), and `gone(key)` the kind of a goal
/// before that is gone.
pub fn goal_diff_through(
    before: &[Goal],
    after: &[Goal],
    parent_of: &dyn Fn(&str) -> Option<String>,
    gone: &dyn Fn(&str) -> ChangeKind,
) -> GoalDiff {
    let mut goals = Vec::new();
    let mut kept_or_parent = vec![false; before.len()];
    for (ai, a) in after.iter().enumerate() {
        if let Some(bi) = before.iter().position(|b| b.key == a.key) {
            kept_or_parent[bi] = true;
            goals.push(compare(ChangeKind::Unchanged, (bi, &before[bi]), (ai, a)));
            continue;
        }
        let mut from = None;
        let mut at = a.parent.clone();
        let mut hops = 0;
        while let Some(p) = at {
            if let Some(bi) = before.iter().position(|b| b.key == p) {
                from = Some(bi);
                break;
            }
            hops += 1;
            if hops > after.len() + before.len() + 64 {
                break;
            }
            at = parent_of(&p);
        }
        match from {
            Some(bi) => {
                kept_or_parent[bi] = true;
                goals.push(compare(ChangeKind::Changed, (bi, &before[bi]), (ai, a)));
            }
            None => goals.push(GoalChange {
                change: ChangeKind::Added,
                before: None,
                after: Some(a.key.clone()),
                before_index: None,
                after_index: Some(ai),
                hyps: Vec::new(),
                target: None,
                user_name: None,
            }),
        }
    }
    for (bi, b) in before.iter().enumerate() {
        if !kept_or_parent[bi] {
            goals.push(GoalChange {
                change: gone(&b.key),
                before: Some(b.key.clone()),
                after: None,
                before_index: Some(bi),
                after_index: None,
                hyps: Vec::new(),
                target: None,
                user_name: None,
            });
        }
    }
    GoalDiff { goals }
}
