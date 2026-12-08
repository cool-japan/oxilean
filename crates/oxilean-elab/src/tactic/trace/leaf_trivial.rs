//! `trivial`: Lean's extensible macro (`Init/Tactics.lean`), whose rules are tried from the
//! most recent one on: `apply And.intro <;> trivial`, `apply True.intro`, `decide`,
//! `contradiction`, `rfl`, `assumption`, and `simp` (line 1199). The first alternative that
//! succeeds is the result.
//!
//! OxiLean runs the alternatives it has: the split of `∧` (each side by `trivial`), `True`,
//! `contradiction`, `rfl` and `assumption`. When none of them closes the goal, the result is
//! the named outcome `unsupported tactic: trivial` (goals unchanged): Lean would go on with
//! `decide` and `simp`, which OxiLean does not run, so it cannot say that `trivial` fails.

use super::leaf_tactics::{main_goal, replace_main, LeafResult};
use super::walker::{LeafError, Walker};
use crate::tactic::{eval_tactic_leaf, TacticError, TacticState};
use oxilean_kernel::Expr;

/// How deep `∧` splits are followed (each level is one `apply And.intro <;> trivial`).
const MAX_AND_DEPTH: usize = 64;

impl Walker<'_, '_> {
    /// `trivial` on the main goal of `state` (see the module documentation).
    pub(super) fn tac_trivial(&mut self, state: &TacticState) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let mut focus = state.clone();
        focus.goals = vec![goal];
        if self.trivial_closes(&focus, 0) {
            Ok(replace_main(state, Vec::new()))
        } else {
            Err(LeafError::Tactic(TacticError::UnknownTactic(
                "trivial".to_string(),
            )))
        }
    }

    /// Whether one of OxiLean's alternatives of `trivial` closes the single goal of `focus`.
    fn trivial_closes(&mut self, focus: &TacticState, depth: usize) -> bool {
        let Some(goal) = focus.goals.first() else {
            return true;
        };
        let target = super::term::whnf(self.env, goal, &goal.target);
        if is_app_of(&target, "And", 2) && depth < MAX_AND_DEPTH {
            if let Ok(split) = self.tac_constructor(focus) {
                let closes_all = split.goals.iter().all(|g| {
                    let mut one = split.clone();
                    one.goals = vec![g.clone()];
                    self.trivial_closes(&one, depth + 1)
                });
                if closes_all {
                    return true;
                }
            }
        }
        if matches!(&target, Expr::Const(n, _) if n.to_string() == "True") {
            return true;
        }
        let closes = |r: Result<TacticState, _>| r.is_ok_and(|s: TacticState| s.goals.is_empty());
        if closes(eval_tactic_leaf(focus, "contradiction", self.env).map_err(|_| ())) {
            return true;
        }
        if closes(self.tac_rfl(focus).map_err(|_| ())) {
            return true;
        }
        closes(self.tac_assumption(focus).map_err(|_| ()))
    }
}

/// Whether `e` is `name` applied to `arity` arguments.
fn is_app_of(e: &Expr, name: &str, arity: usize) -> bool {
    let mut head = e;
    let mut n = 0;
    while let Expr::App(f, _) = head {
        head = f;
        n += 1;
    }
    n == arity && matches!(head, Expr::Const(c, _) if c.to_string() == name)
}
