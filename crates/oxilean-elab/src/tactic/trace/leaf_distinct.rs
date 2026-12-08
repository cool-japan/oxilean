//! The mismatches of the traced tactics that the verdict may charge to the user (section 2.6
//! and D4 of the design): `exact` of a term whose type is certainly distinct from the goal,
//! `apply` whose conclusion is certainly distinct from it for every number of arguments,
//! `rfl` between certainly distinct sides, `assumption` without a hypothesis that could match,
//! `contradiction` on a goal whose hypotheses no rule of Lean's `contradictionCore` can use.
//! Without a certificate the failure is OxiLean's named outcome, as before.

use super::leaf_misc::{goal_local_has_value, spine_of};
use super::leaf_tactics::not_checked;
use super::term::goal_checker;
use super::walker::{LeafError, Walker};
use crate::tactic::Goal;
use crate::tactic::TacticState;
use crate::unify::MVAR_OFFSET;
use crate::verdict::distinct::{
    certainly_distinct, certify_distinct, distinct_evidence, print_user, DistinctEvidence,
    MismatchPlace,
};
use crate::verdict::{certify_confirmed, ConfirmedClass, UserError};
use oxilean_kernel::{Expr, FVarId};

/// Whether no rule of Lean's `contradictionCore` can use a hypothesis of type `ty` in `goal`:
/// `ty` is a sort, `Nat`, or headed by a local without a value, possibly under binders (`p`,
/// `P a`, `p → q`, `∀ n, P n`, `Nat → Prop`). Such a type is not `¬p` (its conclusion is not
/// `False`), not `a ≠ b` (generalized or not), not an equation (of constructors or not), not a
/// closed decidable proposition (`decide` is tried only on types without a local, and a sort
/// or `Nat` is not a proposition), and not an inductive without constructors or with indices
/// (`Nat` has constructors and no index; a local without a value does not reduce).
fn unusable_by_contradiction(goal: &Goal, ty: &Expr) -> bool {
    match ty {
        Expr::Sort(_) => true,
        Expr::Const(c, _) => c.to_string() == "Nat",
        Expr::Pi(_, _, _, body) => unusable_by_contradiction(goal, body),
        _ => {
            let (head, _) = spine_of(ty);
            matches!(head, Expr::FVar(f) if f.0 < MVAR_OFFSET) && !goal_local_has_value(goal, head)
        }
    }
}

/// Whether `e` mentions the constant `name`.
fn mentions_const(e: &Expr, name: &str) -> bool {
    match e {
        Expr::Const(c, _) => c.to_string() == name,
        Expr::App(f, a) => mentions_const(f, name) || mentions_const(a, name),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            mentions_const(t, name) || mentions_const(b, name)
        }
        Expr::Let(_, t, v, b) => {
            mentions_const(t, name) || mentions_const(v, name) || mentions_const(b, name)
        }
        Expr::Proj(_, _, s) => mentions_const(s, name),
        _ => false,
    }
}

impl Walker<'_, '_> {
    /// The failure of a mismatch between `given` and `expected` in `goal` (with the
    /// placeholders `extra` of the elaborated term), whose message `message` names `terms`:
    /// charged to the user when [`certify_distinct`] holds at `place`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mismatch_failure(
        &self,
        goal: &Goal,
        extra: &[(FVarId, Expr)],
        given: &Expr,
        expected: &Expr,
        terms: &[&Expr],
        message: String,
        place: MismatchPlace,
    ) -> LeafError {
        let printable = print_user(message.clone()).is_some();
        let mut tc = goal_checker(self.env, goal, extra);
        let evidence =
            distinct_evidence(&mut tc, given, expected, terms, self.faithful(), printable);
        self.charge(evidence, place, message)
    }

    /// The failure of `assumption` in `goal`: certain when every hypothesis's type is
    /// certainly distinct from the target.
    pub(super) fn assumption_failure(&self, goal: &Goal, message: String) -> LeafError {
        let mut tc = goal_checker(self.env, goal, &[]);
        let target = &goal.target;
        let distinct = goal
            .hypotheses
            .iter()
            .all(|(_, ty)| certainly_distinct(&mut tc, ty, target));
        let verified = goal
            .hypotheses
            .iter()
            .all(|(_, ty)| crate::verdict::distinct::verified_origin(ty))
            && crate::verdict::distinct::verified_origin(target);
        let evidence = DistinctEvidence {
            distinct,
            faithful: self.faithful(),
            propositions: true,
            verified,
            printable: print_user(message.clone()).is_some(),
        };
        self.charge(evidence, MismatchPlace::Unify, message)
    }

    /// The failure of `apply f` (`f : fty`) in `goal`: certain when the conclusion of every
    /// telescope `apply` tries is certainly distinct from the target. `conclusions` holds each
    /// conclusion with the metavariables of its telescope (free variable and type).
    pub(super) fn apply_failure(
        &self,
        goal: &Goal,
        f: &Expr,
        fty: &Expr,
        conclusions: &[(Vec<(FVarId, Expr)>, Expr)],
        message: String,
    ) -> LeafError {
        let distinct = !conclusions.is_empty()
            && conclusions.iter().all(|(metas, concl)| {
                let mut tc = goal_checker(self.env, goal, metas);
                certainly_distinct(&mut tc, concl, &goal.target)
            });
        let verified = [f, fty, &goal.target]
            .iter()
            .all(|e| crate::verdict::distinct::verified_origin(e));
        let evidence = DistinctEvidence {
            distinct,
            faithful: self.faithful(),
            propositions: true,
            verified,
            printable: print_user(message.clone()).is_some(),
        };
        self.charge(evidence, MismatchPlace::Unify, message)
    }

    /// The failure of `contradiction` on the main goal of `state`, charged to the user when
    /// Lean's `contradictionCore` (`Lean/Meta/Tactic/Contradiction.lean`) certainly finds
    /// nothing: the target holds no `False.elim` (`nestedFalseElim`), and no rule of its loop
    /// applies to any hypothesis (see [`unusable_by_contradiction`]). `None` when the guard
    /// does not hold: the failure stays OxiLean's named outcome.
    pub(super) fn contradiction_failure(&self, state: &TacticState) -> Option<LeafError> {
        let goal = state.goals.first()?;
        // Lean's loop walks the whole local context: every entry of OxiLean's (a `let` too)
        // must be a hypothesis the guard looks at.
        let covered = goal
            .local_ctx
            .iter()
            .all(|(n, ty, _)| goal.hypotheses.iter().any(|(m, t)| m == n && t == ty));
        let guard = self.faithful()
            && covered
            && goal
                .hypotheses
                .iter()
                .all(|(_, ty)| unusable_by_contradiction(goal, ty))
            && !mentions_const(&goal.target, "False.elim")
            && goal
                .hypotheses
                .iter()
                .all(|(_, ty)| crate::verdict::distinct::verified_origin(ty))
            && crate::verdict::distinct::verified_origin(&goal.target);
        let message = format!(
            "Tactic `contradiction` failed\n\n{}",
            super::render::render_goal(self.env, goal).pretty
        );
        print_user(message.clone())?;
        let cert = certify_confirmed(ConfirmedClass::ContradictionAtomsOnly, guard).ok()?;
        Some(LeafError::User(UserError {
            cert,
            message,
            subject: None,
        }))
    }

    fn charge(
        &self,
        evidence: DistinctEvidence,
        place: MismatchPlace,
        message: String,
    ) -> LeafError {
        match certify_distinct(place, evidence) {
            Ok(cert) => LeafError::User(UserError {
                cert,
                message,
                subject: None,
            }),
            Err(_) => not_checked(message),
        }
    }
}
