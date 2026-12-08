//! `have`, `show`, `specialize`, `assumption`, `rfl`, `sorry`.

use super::leaf_apply::def_eq_in;
use super::leaf_tactics::{
    find_hyp, main_goal, not_checked, parse_between, replace_main, show_expr, source_of, term_arg,
    tokens, with_target, LeafResult,
};
use super::render::{hyp_fvar, render_goal};
use super::term::{def_eq, whnf};
use super::walker::Walker;
use crate::tactic::{Goal, TacticState};
use crate::unify::{apply_meta_assignments, unify_meta_aware};
use oxilean_kernel::{Expr, Name};
use oxilean_parse::{Located, SurfaceExpr, TacticArg, TacticCall, TacticNode};
use std::collections::HashMap;

/// `goal` without its hypothesis at `index`. The free variable it stood for keeps its name for
/// printing (it moves to the front of [`Goal::fvars`], so the other hypotheses of that name
/// keep theirs).
pub(super) fn remove_hyp_at(goal: &mut Goal, index: usize) {
    let fvar = hyp_fvar(goal, index);
    let (name, _) = goal.hypotheses.remove(index);
    if goal.local_ctx.len() == goal.hypotheses.len() + 1 {
        goal.local_ctx.remove(index);
    } else if let Some(pos) = goal.local_ctx.iter().rposition(|(n, _, _)| *n == name) {
        goal.local_ctx.remove(pos);
    }
    if let Some(f) = fvar {
        if let Some(pos) = goal.fvars.iter().position(|(_, x)| *x == f) {
            let entry = goal.fvars.remove(pos);
            goal.fvars.insert(0, entry);
        }
    }
}

/// The head of an application, as written.
fn surface_head(term: &Located<SurfaceExpr>) -> &Located<SurfaceExpr> {
    match &term.value {
        SurfaceExpr::App(f, _) => surface_head(f),
        _ => term,
    }
}

impl Walker<'_, '_> {
    /// `have h : t := e`, `have h : t := by …`, `have : t := e` (named `this`), `have h := e`.
    pub(super) fn tac_have(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let toks = tokens(call);
        let block = call.args.iter().find_map(|a| match a {
            TacticArg::By(b) => Some(b.as_ref()),
            _ => None,
        });
        let first = toks.first().map(|t| t.value.as_str());
        let name = match first {
            Some(":") | Some(":=") | None => "this".to_string(),
            Some(n) => n.to_string(),
        };
        if name.starts_with('⟨') {
            return self.tac_have_pattern(state, node, call);
        }
        let colon = toks.iter().position(|t| t.value == ":");
        let assign = toks.iter().position(|t| t.value == ":=");
        let node_end = node.span.end;
        let value_start = match (assign, block) {
            (Some(a), _) => Some(toks[a].span.end),
            (None, Some(b)) => Some(b.span.start),
            (None, None) => None,
        };
        let ty_term = match colon {
            Some(c) => {
                let end = assign
                    .map(|a| toks[a].span.start)
                    .or(block.map(|b| b.span.start))
                    .unwrap_or(node_end);
                Some(parse_between(node, toks[c].span.end, end)?)
            }
            None => None,
        };
        // Lean's `have h : t := by tacs` macro moves the tactics out of the term: the block has
        // no node of its own, only the `by` token has (see `StepKind::Block`). Without a type
        // the macro is `refine_lift have …`, and the block is an ordinary term-level `by`.
        if let (Some(b), Some(_)) = (block, colon) {
            super::recorder::mark_tactic_block(&b.span);
        }
        let value_term = match (block, value_start) {
            (Some(b), _) => Located {
                value: SurfaceExpr::ByTactic(Box::new(b.clone())),
                span: b.span.clone(),
            },
            (None, Some(start)) => parse_between(node, start, node_end)?,
            (None, None) => return Err(not_checked("have: expected `:=`")),
        };
        let ty = match &ty_term {
            Some(t) => Some(
                self.elab
                    .elab_term(&goal, t, None, source_of(node))
                    .map_err(not_checked)?
                    .expr,
            ),
            None => None,
        };
        let el = self
            .elab
            .elab_term(&goal, &value_term, ty.as_ref(), source_of(node))
            .map_err(not_checked)?;
        if !el.holes.is_empty() || el.natural_holes > 0 {
            return Err(not_checked("don't know how to synthesize placeholder"));
        }
        let value_ty = el
            .ty
            .clone()
            .ok_or_else(|| not_checked("have: cannot infer the type of the value"))?;
        let ty = match ty {
            Some(t) => {
                if !def_eq_in(self.env, &goal, &el.placeholders, &value_ty, &t) {
                    return Err(not_checked(format!(
                        "Type mismatch\n  {}\nhas type\n  {}\nbut is expected to have type\n  {}",
                        show_expr(self, &goal, &el.expr),
                        show_expr(self, &goal, &value_ty),
                        show_expr(self, &goal, &t)
                    )));
                }
                t
            }
            None => value_ty,
        };
        let fvar = self.elab.fresh_fvar();
        let mut g = with_target(&goal, goal.target.clone());
        g.add_local(Name::str(name), fvar, ty);
        Ok(replace_main(state, vec![g]))
    }

    /// `show t`: the first goal whose target unifies with `t` gets `t` as its target and becomes
    /// the main goal.
    pub(super) fn tac_show(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let term = &term_arg(node, call)?;
        let mut last = not_checked("show: no goal matches");
        for (i, g) in state.goals.iter().enumerate() {
            let el = match self.elab.elab_term(g, term, None, source_of(node)) {
                Ok(el) => el,
                Err(e) => {
                    last = not_checked(e);
                    continue;
                }
            };
            let mut sol = HashMap::new();
            let shown = if unify_meta_aware(&el.expr, &g.target, &mut sol).is_ok() {
                apply_meta_assignments(&el.expr, &sol)
            } else {
                el.expr.clone()
            };
            if def_eq(self.env, g, &shown, &g.target) {
                let new = with_target(g, shown);
                let mut out = state.clone();
                out.goals.remove(i);
                out.goals.insert(0, new);
                return Ok(out);
            }
            last = not_checked(format!(
                "Type mismatch\n  {}\nis not definitionally equal to\n  {}",
                show_expr(self, g, &shown),
                show_expr(self, g, &g.target)
            ));
        }
        Err(last)
    }

    /// `specialize h a b`: `h` is replaced by `h a b` as Lean's `MVarId.replace` does: asserted
    /// right after the later of `h` and the last hypothesis its new type mentions, the old `h`
    /// cleared unless something depends on it.
    pub(super) fn tac_specialize(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let term = &term_arg(node, call)?;
        let head = match &surface_head(term).value {
            SurfaceExpr::Var(n) => n.clone(),
            _ => String::new(),
        };
        let index = find_hyp(&goal, &head).ok_or_else(|| {
            not_checked("'specialize' requires a term of the form `h x_1 .. x_n` where `h` appears in the local context")
        })?;
        let el = self
            .elab
            .elab_term(&goal, term, None, source_of(node))
            .map_err(not_checked)?;
        if !el.holes.is_empty() || el.natural_holes > 0 {
            return Err(not_checked("don't know how to synthesize placeholder"));
        }
        let ty = el
            .ty
            .clone()
            .ok_or_else(|| not_checked("specialize: cannot infer the type of the term"))?;
        // Lean's `MVarId.replace` (`Lean/Meta/Tactic/Replace.lean:76`, `assertAfter'`): the new
        // hypothesis goes right after the old one, or after the latest hypothesis its type
        // mentions when that one comes later; then the old one is cleared.
        let after = (0..goal.hypotheses.len())
            .filter(|j| hyp_fvar(&goal, *j).is_some_and(|f| mentions_fvar(&ty, f)))
            .fold(index, usize::max);
        // Lean's `tryClear`: the old hypothesis stays (under its now shadowed, inaccessible
        // name `h✝`) when another hypothesis or the target depends on it.
        let old = hyp_fvar(&goal, index);
        let depended_on = old.is_some_and(|f| {
            mentions_fvar(&goal.target, f)
                || goal
                    .hypotheses
                    .iter()
                    .enumerate()
                    .any(|(j, (_, t))| j != index && mentions_fvar(t, f))
        });
        let mut g = with_target(&goal, goal.target.clone());
        if !depended_on {
            remove_hyp_at(&mut g, index);
        }
        let fvar = self.elab.fresh_fvar();
        g.add_local(Name::str(head), fvar, ty);
        // `add_local` appended it: move it to its place (`after` counted before the removal,
        // so it is the index right behind that hypothesis now; when the old one stays, one
        // further).
        let behind = if depended_on { after + 1 } else { after };
        let at = behind.min(g.hypotheses.len() - 1);
        if let Some(entry) = g.hypotheses.pop() {
            g.hypotheses.insert(at, entry);
        }
        if g.local_ctx.len() == g.hypotheses.len() {
            if let Some(entry) = g.local_ctx.pop() {
                g.local_ctx.insert(at, entry);
            }
        }
        Ok(replace_main(state, vec![g]))
    }

    /// `assumption`: a hypothesis whose type is the target (the latest first).
    pub(super) fn tac_assumption(&mut self, state: &TacticState) -> LeafResult {
        let goal = main_goal(state)?;
        let found = goal
            .hypotheses
            .iter()
            .rev()
            .any(|(_, ty)| def_eq(self.env, goal, ty, &goal.target));
        if found {
            Ok(replace_main(state, Vec::new()))
        } else {
            let message = format!(
                "Tactic `assumption` failed\n\n{}",
                render_goal(self.env, goal).pretty
            );
            Err(self.assumption_failure(goal, message))
        }
    }

    /// `rfl`: the two sides of an `=` / `↔` / `HEq` target are definitionally equal.
    pub(super) fn tac_rfl(&mut self, state: &TacticState) -> LeafResult {
        let goal = main_goal(state)?;
        let sides = |e: &Expr| -> Option<(Expr, Expr)> {
            let mut args = Vec::new();
            let mut head = e;
            while let Expr::App(f, a) = head {
                args.push((**a).clone());
                head = f;
            }
            args.reverse();
            match head {
                Expr::Const(n, _) => match (n.to_string().as_str(), args.len()) {
                    ("Eq", 3) => Some((args[1].clone(), args[2].clone())),
                    ("Iff", 2) => Some((args[0].clone(), args[1].clone())),
                    ("HEq", 4) => Some((args[1].clone(), args[3].clone())),
                    _ => None,
                },
                _ => None,
            }
        };
        // Lean's `applyRfl` (`Lean/Meta/Tactic/Rfl.lean:66`) reads the target after `whnfR`
        // (only reducible definitions unfold): with fewer than two arguments it is no binary
        // relation; otherwise its last two arguments are the sides. OxiLean decides it on a
        // target whose head is rigid as written (a hypothesis, an inductive type, a sort, a
        // `∀`), which `whnfR` leaves as it is.
        let (head, args) = spine_of(&goal.target);
        let rigid_as_written = match head {
            Expr::FVar(_) | Expr::Sort(_) | Expr::Pi(..) => {
                super::walker::rigid_head(self.env, &goal.target)
                    && !goal_local_has_value(goal, head)
            }
            Expr::Const(name, _) => self.env.get_inductive_val(name).is_some(),
            _ => false,
        };
        if rigid_as_written && args.len() < 2 {
            let message = format!(
                "Tactic `rfl` failed: Expected the goal to be a binary relation\n\nHint: \
                 Reflexivity tactics can only be used on goals of the form `x ~ x` or `R x x`\n\n{}",
                render_goal(self.env, goal).pretty
            );
            return Err(self.shape_failure(
                crate::verdict::GoalShape::NotRelation,
                goal,
                &goal.target,
                message,
            ));
        }
        let general = (rigid_as_written && args.len() >= 2)
            .then(|| (args[args.len() - 2].clone(), args[args.len() - 1].clone()));
        let (lhs, rhs) = match sides(&goal.target).or(general) {
            Some(s) => s,
            None => sides(&whnf(self.env, goal, &goal.target)).ok_or_else(|| {
                not_checked(format!(
                    "The rfl tactic failed. Possible reasons:\n- The goal is not a reflexive relation (neither `=` nor a relation with a @[refl] lemma).\n\n{}",
                    render_goal(self.env, goal).pretty
                ))
            })?,
        };
        let relation =
            sides(&goal.target).is_some() || sides(&whnf(self.env, goal, &goal.target)).is_some();
        if def_eq(self.env, goal, &lhs, &rhs) {
            if !relation {
                // The sides agree but the relation is none of `Eq` / `Iff` / `HEq`: Lean looks
                // for a `[refl]` lemma, which OxiLean does not have.
                return Err(not_checked(format!(
                    "The rfl tactic failed: OxiLean knows no `[refl]` lemma for this relation\n\n{}",
                    render_goal(self.env, goal).pretty
                )));
            }
            Ok(replace_main(state, Vec::new()))
        } else {
            let message = format!(
                "Tactic `rfl` failed: The left-hand side\n  {}\nis not definitionally equal to the right-hand side\n  {}\n\n{}",
                show_expr(self, goal, &lhs),
                show_expr(self, goal, &rhs),
                render_goal(self.env, goal).pretty
            );
            // Lean's `rfl` unifies the two sides and inserts nothing (D4 of the design).
            Err(self.mismatch_failure(
                goal,
                &[],
                &lhs,
                &rhs,
                &[&goal.target],
                message,
                crate::verdict::distinct::MismatchPlace::Unify,
            ))
        }
    }

    /// `sorry` / `admit`: the main goal is admitted. In an admitting session the user's
    /// `sorry` is recorded, so the block that ran it counts it ([`crate::admit::session`]).
    pub(super) fn tac_sorry(&mut self, state: &TacticState, node: &TacticNode) -> LeafResult {
        let main = main_goal(state)?;
        super::recorder::admit_goal(main.key.clone(), super::types::AdmissionCause::Sorry);
        crate::admit::session::note_user_sorry_step(node.bytes);
        Ok(replace_main(state, Vec::new()))
    }
}

/// The head of `e` and its arguments.
pub(super) fn spine_of(e: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut head = e;
    while let Expr::App(f, a) = head {
        args.push(a.as_ref());
        head = f;
    }
    args.reverse();
    (head, args)
}

/// Whether `head` is a hypothesis of `goal` with a value (a `let`, which `whnfR` unfolds).
pub(super) fn goal_local_has_value(goal: &Goal, head: &Expr) -> bool {
    match head {
        Expr::FVar(f) => goal.fvars.iter().filter(|(_, v)| v == f).any(|(n, _)| {
            goal.local_ctx
                .iter()
                .any(|(m, _, val)| m == n && val.is_some())
        }),
        _ => false,
    }
}

/// Whether `e` mentions the free variable `f`.
fn mentions_fvar(e: &Expr, f: oxilean_kernel::FVarId) -> bool {
    match e {
        Expr::FVar(x) => *x == f,
        Expr::App(a, b) => mentions_fvar(a, f) || mentions_fvar(b, f),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => mentions_fvar(t, f) || mentions_fvar(b, f),
        Expr::Let(_, t, v, b) => mentions_fvar(t, f) || mentions_fvar(v, f) || mentions_fvar(b, f),
        Expr::Proj(_, _, x) => mentions_fvar(x, f),
        _ => false,
    }
}
