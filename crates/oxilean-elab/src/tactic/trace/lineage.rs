//! Goal keys: which step created a goal, and the goal it came from.

use super::faults::{self, TraceFault};
use super::types::{GoalKey, GoalOrigin, StepPath};
use crate::tactic::functions::fresh_mvar_id;
use crate::tactic::Goal;

/// Where the goals created now come from.
#[derive(Clone, Debug)]
pub struct KeySource {
    /// The declaration.
    pub decl: String,
    /// The written path of the step (or the block's entry path).
    pub step: StepPath,
    /// The run of the step.
    pub run: usize,
    /// Block entry or step result.
    pub origin: GoalOrigin,
}

impl KeySource {
    /// The key of the `index`-th goal created by this source.
    pub fn key(&self, index: usize) -> GoalKey {
        let run = if faults::active(TraceFault::KeysFromGlobalCounter) {
            fresh_mvar_id() as usize
        } else {
            self.run
        };
        GoalKey {
            decl: self.decl.clone(),
            step: self.step.clone(),
            run,
            index,
            origin: self.origin,
        }
    }
}

/// Whether `a` and `b` are the same goal: the same metavariable with the same hypotheses and
/// target (the case tag may differ: `case tag =>` only takes the tag away).
fn same_goal(a: &Goal, b: &Goal) -> bool {
    a.mvar_id == b.mvar_id && a.target == b.target && a.hypotheses == b.hypotheses
}

/// Gives every goal of `after` that is not a goal of `before` a key from `source`, in order,
/// and a parent: the goal of `before` it was changed from (same metavariable), else the focused
/// goal of `before`. A goal created now also gets a fresh metavariable number, so a tactic that
/// changed a goal in place does not leave two different goals with one number.
pub fn assign_keys(before: &[Goal], after: &mut [Goal], source: &KeySource) {
    let focus_key = before.first().and_then(|g| g.key.clone());
    let mut index = 0;
    for goal in after.iter_mut() {
        if let Some(old) = before.iter().find(|b| same_goal(b, goal)) {
            goal.key = old.key.clone();
            goal.parent = old.parent.clone();
            continue;
        }
        let changed_from = before
            .iter()
            .find(|b| b.mvar_id == goal.mvar_id)
            .and_then(|b| b.key.clone());
        goal.parent = changed_from.or_else(|| focus_key.clone());
        goal.key = Some(source.key(index));
        goal.mvar_id = fresh_mvar_id();
        index += 1;
    }
}
