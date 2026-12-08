//! `exact`, `apply`, `refine`, `constructor`, `left`, `right`, `exists`.
//!
//! Term arguments are elaborated in the goal's local context ([`super::term::TermElab`]) and
//! checked by the kernel against the target (with the placeholders of nested `by` blocks and
//! the `?_` holes in scope). `apply` follows Lean's `MVarId.apply`: the function is applied to
//! fresh metavariables for `n - m … n` of its arguments (`n` its binders, `m` the target's), the
//! first count whose conclusion unifies with the target wins, and every argument unification
//! left open is a new goal, the non-dependent ones first. Case tags as Lean gives them: when one
//! new goal comes out it keeps the parent's tag, otherwise each gets its binder's name under the
//! parent's tag (`left`, `right`, `right.left`, `mp`, `mpr`).

use super::leaf_tactics::{
    append_tag, binder_base, main_goal, not_checked, replace_main, set_tag, show_expr, source_of,
    term_arg, terms, with_target, LeafResult,
};
use super::render::user_name;
use super::term::{goal_checker, whnf};
use super::walker::{LeafError, Walker};
use crate::tactic::{Goal, TacticState};
use crate::unify::{apply_meta_assignments, unify_meta_aware, MVAR_OFFSET};
use crate::verdict::distinct::MismatchPlace;
use oxilean_kernel::{beta_normalize, instantiate, Expr, FVarId, Name};
use oxilean_parse::{TacticCall, TacticNode};
use std::collections::HashMap;

/// A metavariable for an argument of an applied function (or a binder of a rewrite rule).
pub(super) struct ArgMeta {
    /// The metavariable's id.
    pub(super) id: u64,
    /// Its type (the binder's domain).
    pub(super) ty: Expr,
    /// The binder's name.
    pub(super) name: Name,
}

fn mvar(id: u64) -> Expr {
    Expr::FVar(FVarId(MVAR_OFFSET + id))
}

fn mentions_meta(e: &Expr, id: u64) -> bool {
    match e {
        Expr::FVar(f) => f.0 == MVAR_OFFSET + id,
        Expr::App(f, a) => mentions_meta(f, id) || mentions_meta(a, id),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            mentions_meta(t, id) || mentions_meta(b, id)
        }
        Expr::Let(_, t, v, b) => {
            mentions_meta(t, id) || mentions_meta(v, id) || mentions_meta(b, id)
        }
        Expr::Proj(_, _, x) => mentions_meta(x, id),
        _ => false,
    }
}

/// Whether `a` and `b` are definitionally equal in `goal`'s context with `extra` locals.
pub(super) fn def_eq_in(
    env: &oxilean_kernel::Environment,
    goal: &Goal,
    extra: &[(FVarId, Expr)],
    a: &Expr,
    b: &Expr,
) -> bool {
    if a == b {
        return true;
    }
    let mut tc = goal_checker(env, goal, extra);
    tc.is_def_eq(a, b)
}

/// The `Type mismatch` of Lean's `exact` (and `refine`): `e : ty` elaborated against the
/// target (with the placeholders `extra`). Charged to the user when the types are certainly
/// distinct propositions (D4 of the design).
fn mismatch(
    walker: &Walker<'_, '_>,
    goal: &Goal,
    extra: &[(FVarId, Expr)],
    e: &Expr,
    ty: &Expr,
) -> LeafError {
    let message = format!(
        "Type mismatch\n  {}\nhas type\n  {}\nbut is expected to have type\n  {}",
        show_expr(walker, goal, e),
        show_expr(walker, goal, ty),
        show_expr(walker, goal, &goal.target)
    );
    walker.mismatch_failure(
        goal,
        extra,
        ty,
        &goal.target,
        &[e],
        message,
        MismatchPlace::Expected,
    )
}

impl Walker<'_, '_> {
    /// The number of binders `ty` shows, unfolding to weak head normal form between them.
    fn count_binders(&self, goal: &Goal, ty: &Expr) -> usize {
        self.binders_and_head(goal, ty).0
    }

    /// The number of binders of `ty` after reduction (Lean's `getExpectedNumArgsAux`), and
    /// whether the head of the conclusion is a metavariable (Lean opens the binders with free
    /// variables there, so a bound variable at the head does not count: only a hole of the
    /// applied term does).
    fn binders_and_head(&self, goal: &Goal, ty: &Expr) -> (usize, bool) {
        let mut cur = ty.clone();
        let mut n = 0;
        loop {
            if !matches!(cur, Expr::Pi(..)) {
                cur = whnf(self.env, goal, &cur);
            }
            match cur {
                Expr::Pi(_, _, _, body) => {
                    // A dummy free variable for the bound one: only the shape is counted.
                    cur = instantiate(&body, &Expr::FVar(FVarId(u64::MAX - n as u64)));
                    n += 1;
                }
                _ => {
                    let mut head = &cur;
                    while let Expr::App(f, _) = head {
                        head = f;
                    }
                    // The dummies of the binders are `u64::MAX - j`, far above the
                    // metavariables (from `MVAR_OFFSET`, below `u64::MAX / 4`).
                    let meta = matches!(head, Expr::FVar(FVarId(id))
                        if *id >= MVAR_OFFSET && *id < u64::MAX / 4);
                    return (n, meta);
                }
            }
        }
    }

    /// `fty` opened with `k` fresh metavariables: the metavariables and the conclusion.
    fn telescope(&mut self, goal: &Goal, fty: &Expr, k: usize) -> Option<(Vec<ArgMeta>, Expr)> {
        let mut cur = fty.clone();
        let mut metas = Vec::with_capacity(k);
        for _ in 0..k {
            if !matches!(cur, Expr::Pi(..)) {
                cur = whnf(self.env, goal, &cur);
            }
            let Expr::Pi(_, name, dom, body) = cur else {
                return None;
            };
            let id = self.elab.fresh_meta();
            metas.push(ArgMeta {
                id,
                ty: (*dom).clone(),
                name: name.clone(),
            });
            cur = instantiate(&body, &mvar(id));
        }
        Some((metas, cur))
    }

    /// Unifies `concl` with the target of `goal` (also after reducing both to weak head normal
    /// form).
    fn unify_target(&self, goal: &Goal, concl: &Expr, sol: &mut HashMap<u64, Expr>) -> bool {
        let mut first = sol.clone();
        if unify_meta_aware(concl, &goal.target, &mut first).is_ok() {
            *sol = first;
            return true;
        }
        let c = whnf(self.env, goal, concl);
        let t = whnf(self.env, goal, &goal.target);
        let mut second = sol.clone();
        if unify_meta_aware(&c, &t, &mut second).is_ok() {
            *sol = second;
            return true;
        }
        false
    }

    /// The new goals of `f : fty` applied to the main goal `goal` (Lean's `apply`).
    pub(super) fn apply_expr(
        &mut self,
        goal: &Goal,
        f: &Expr,
        fty: &Expr,
    ) -> Result<Vec<Goal>, LeafError> {
        let (n, mvar_head) = self.binders_and_head(goal, fty);
        let m = self.count_binders(goal, &goal.target);
        // Lean's `MVarId.apply`: with a conclusion whose head is one of the opened binders
        // (a metavariable), only the full telescope is tried.
        let start = if mvar_head { n } else { n.saturating_sub(m) };
        // Each conclusion tried, with its metavariables (for the certificate of the failure).
        let mut tried: Vec<(Vec<(FVarId, Expr)>, Expr)> = Vec::new();
        // The binder names of the metavariables of the first conclusion tried.
        let mut first_names: Vec<(u64, Name)> = Vec::new();
        let mut complete = true;
        for k in start..=n {
            let Some((metas, concl)) = self.telescope(goal, fty, k) else {
                complete = false;
                continue;
            };
            let mut sol = HashMap::new();
            if !self.unify_target(goal, &concl, &mut sol) {
                let typed = metas
                    .iter()
                    .map(|m| (FVarId(MVAR_OFFSET + m.id), m.ty.clone()));
                if tried.is_empty() {
                    first_names = metas.iter().map(|m| (m.id, m.name.clone())).collect();
                }
                tried.push((typed.collect(), concl));
                continue;
            }
            return Ok(self.new_goals(goal, &metas, &sol));
        }
        // Lean's `throwApplyError` (`Lean/Meta/Tactic/Apply.lean:29`): the conclusion after the
        // fewest arguments tried, with the full type in a note, or the type when none is tried.
        let shown_f = show_expr(self, goal, f);
        // Lean's `forallMetaTelescope` gives each metavariable its binder's name, which the
        // message prints (`P (Nat.succ ?n)`); an anonymous binder's stays unnamed.
        for (id, name) in &first_names {
            let base = name.to_string();
            if !base.is_empty() && base != "_" && !base.contains('✝') {
                super::pp::name_meta(*id, &base);
            }
        }
        // A conclusion that would print a metavariable without a name is not shown (no
        // internal form on a surface): the message then shows the type, as Lean's does when
        // no conclusion is tried.
        let shown_concl = tried
            .first()
            .map(|(_, concl)| show_expr(self, goal, concl))
            .filter(|text| crate::verdict::distinct::print_user(text.clone()).is_some());
        // Lean shows the conclusion whenever a binder was opened; a message without it is not
        // Lean's text, so that failure is not charged to the user.
        let unprintable = start > 0 && !tried.is_empty() && shown_concl.is_none();
        let what = match shown_concl {
            Some(concl) if start > 0 => format!(
                "the conclusion of `{shown_f}`\n  {concl}\nwith the goal\n  {}\n\nNote: The full type of `{shown_f}` is\n  {}",
                show_expr(self, goal, &goal.target),
                show_expr(self, goal, fty)
            ),
            _ => format!(
                "the type of `{shown_f}`\n  {}\nwith the goal\n  {}",
                show_expr(self, goal, fty),
                show_expr(self, goal, &goal.target)
            ),
        };
        let message = format!(
            "Tactic `apply` failed: could not unify {what}\n\n{}",
            super::render::render_goal(self.env, goal).pretty
        );
        if !complete || unprintable {
            return Err(not_checked(message));
        }
        Err(self.apply_failure(goal, f, fty, &tried, message))
    }

    /// The goals for the metavariables `metas` that `sol` leaves open: the non-dependent first,
    /// tagged as Lean's `apply` tags them.
    fn new_goals(&self, goal: &Goal, metas: &[ArgMeta], sol: &HashMap<u64, Expr>) -> Vec<Goal> {
        let open: Vec<(&ArgMeta, Expr)> = metas
            .iter()
            .filter(|m| !sol.contains_key(&m.id))
            .map(|m| (m, beta_normalize(&apply_meta_assignments(&m.ty, sol))))
            .collect();
        let dependent = |id: u64| {
            open.iter()
                .any(|(o, ty)| o.id != id && mentions_meta(ty, id))
        };
        let mut ordered: Vec<&(&ArgMeta, Expr)> =
            open.iter().filter(|(m, _)| !dependent(m.id)).collect();
        ordered.extend(open.iter().filter(|(m, _)| dependent(m.id)));
        let parent = user_name(goal);
        let single = open.len() == 1;
        ordered
            .into_iter()
            .map(|(m, ty)| {
                let mut g = with_target(goal, ty.clone());
                let tag = if single {
                    parent.clone()
                } else {
                    append_tag(parent.as_deref(), Some(&binder_base(&m.name)))
                };
                // Lean's `setTag` also names the metavariable: another goal that mentions it
                // prints `?w`, not `?m.5`.
                if let Some(t) = &tag {
                    super::pp::name_meta(m.id, t);
                }
                set_tag(&mut g, tag);
                g
            })
            .collect()
    }

    /// `exact e`.
    pub(super) fn tac_exact(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let term = &term_arg(node, call)?;
        let el = self
            .elab
            .elab_term(&goal, term, Some(&goal.target), source_of(node))
            .map_err(not_checked)?;
        if !el.holes.is_empty() || el.natural_holes > 0 {
            return Err(not_checked(format!(
                "don't know how to synthesize placeholder\ncontext:\n{}",
                super::render::render_goal(self.env, &goal).pretty
            )));
        }
        let ty = el.ty.clone().ok_or_else(|| {
            not_checked(format!(
                "cannot infer the type of `{}`",
                show_expr(self, &goal, &el.expr)
            ))
        })?;
        if !def_eq_in(self.env, &goal, &el.placeholders, &ty, &goal.target) {
            return Err(mismatch(self, &goal, &el.placeholders, &el.expr, &ty));
        }
        Ok(replace_main(state, Vec::new()))
    }

    /// `apply e`.
    pub(super) fn tac_apply(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let term = &term_arg(node, call)?;
        let el = self
            .elab
            .elab_term(&goal, term, None, source_of(node))
            .map_err(not_checked)?;
        let ty = el.ty.clone().ok_or_else(|| {
            not_checked(format!(
                "cannot infer the type of `{}`",
                show_expr(self, &goal, &el.expr)
            ))
        })?;
        let mut goals = self.apply_expr(&goal, &el.expr, &ty)?;
        for (_, hole_ty, name) in &el.holes {
            let mut g = with_target(&goal, hole_ty.clone());
            set_tag(&mut g, name.clone());
            goals.push(g);
        }
        Ok(replace_main(state, goals))
    }

    /// `refine e`: the `?_` / `?x` holes of `e` are the new goals.
    pub(super) fn tac_refine(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let term = &term_arg(node, call)?;
        let el = self
            .elab
            .elab_term(&goal, term, Some(&goal.target), source_of(node))
            .map_err(not_checked)?;
        if el.natural_holes > 0 {
            return Err(not_checked(format!(
                "don't know how to synthesize placeholder\ncontext:\n{}",
                super::render::render_goal(self.env, &goal).pretty
            )));
        }
        let mut extra = el.placeholders.clone();
        for (m, t, _) in &el.holes {
            if let Expr::FVar(f) = m {
                extra.push((*f, t.clone()));
            }
        }
        let ty = el.ty.clone().ok_or_else(|| {
            not_checked(format!(
                "cannot infer the type of `{}`",
                show_expr(self, &goal, &el.expr)
            ))
        })?;
        if !def_eq_in(self.env, &goal, &extra, &ty, &goal.target) {
            return Err(mismatch(self, &goal, &extra, &el.expr, &ty));
        }
        let parent = user_name(&goal);
        let anonymous = el.holes.iter().filter(|(_, _, n)| n.is_none()).count();
        let mut index = 0;
        let mut goals = Vec::new();
        for (_, hole_ty, name) in &el.holes {
            let mut g = with_target(&goal, hole_ty.clone());
            let tag = match name {
                Some(n) => Some(n.clone()),
                None => {
                    index += 1;
                    if anonymous == 1 {
                        parent.clone()
                    } else {
                        append_tag(parent.as_deref(), Some(&format!("refine_{index}")))
                    }
                }
            };
            set_tag(&mut g, tag);
            goals.push(g);
        }
        Ok(replace_main(state, goals))
    }

    /// The inductive type the target of `goal` is an application of: its name, levels and the
    /// constructors.
    fn target_inductive(
        &self,
        tactic: &str,
        goal: &Goal,
    ) -> Result<(Vec<oxilean_kernel::Level>, Vec<Name>), LeafError> {
        let target = whnf(self.env, goal, &goal.target);
        let mut head = &target;
        while let Expr::App(f, _) = head {
            head = f;
        }
        // Lean's `MVarId.constructor` / `apply`: "target is not an inductive datatype"
        // (`Lean/Meta/Tactic/Constructor.lean:29`), certified on a rigid target.
        let not_inductive = || {
            let message = format!(
                "Tactic `{tactic}` failed: target is not an inductive datatype\n\n{}",
                super::render::render_goal(self.env, goal).pretty
            );
            self.shape_failure(
                crate::verdict::GoalShape::NotInductive,
                goal,
                &goal.target,
                message,
            )
        };
        let Expr::Const(name, levels) = head else {
            return Err(not_inductive());
        };
        let ival = self.env.get_inductive_val(name).ok_or_else(not_inductive)?;
        Ok((levels.clone(), ival.ctors.clone()))
    }

    /// Lean's `throwTacticEx tactic goal msg` (`mkTacticExMsg`): "Tactic `t` failed: msg" and
    /// the goal.
    fn tactic_ex(&self, tactic: &str, goal: &Goal, msg: &str) -> LeafError {
        not_checked(format!(
            "Tactic `{tactic}` failed: {msg}\n\n{}",
            super::render::render_goal(self.env, goal).pretty
        ))
    }

    /// `constructor`: the first constructor of the target's type that applies.
    pub(super) fn tac_constructor(&mut self, state: &TacticState) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let (levels, ctors) = self.target_inductive("constructor", &goal)?;
        // Lean's `MVarId.constructor`: the first constructor `apply` accepts; when none does,
        // "no applicable constructor found" (the errors of the attempts are dropped).
        for ctor in ctors {
            let Some(cty) = self.env.instantiate_const_type(&ctor, &levels) else {
                continue;
            };
            if let Ok(goals) =
                self.apply_expr(&goal, &Expr::Const(ctor.clone(), levels.clone()), &cty)
            {
                return Ok(replace_main(state, goals));
            }
        }
        Err(self.tactic_ex("constructor", &goal, "no applicable constructor found"))
    }

    /// `left` / `right`: the first / second constructor of a two-constructor type.
    pub(super) fn tac_nth_constructor(
        &mut self,
        state: &TacticState,
        name: &str,
        index: usize,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let (levels, ctors) = self.target_inductive(name, &goal)?;
        if ctors.len() != 2 {
            return Err(self.tactic_ex(
                name,
                &goal,
                &format!("{name} tactic works for inductive types with exactly 2 constructors"),
            ));
        }
        let ctor = &ctors[index];
        let cty = self
            .env
            .instantiate_const_type(ctor, &levels)
            .ok_or_else(|| not_checked(format!("unknown constructor {ctor}")))?;
        let goals = self.apply_expr(&goal, &Expr::Const(ctor.clone(), levels), &cty)?;
        Ok(replace_main(state, goals))
    }

    /// `exists x, y`: Lean's `refine ⟨x, y, ?_⟩; try trivial`.
    pub(super) fn tac_exists(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let mut goal = main_goal(state)?.clone();
        for witness in terms(call) {
            let (levels, ctors) = self
                .target_inductive("exists", &goal)
                .map_err(|_| not_checked("target is not an inductive datatype"))?;
            let [ctor] = ctors.as_slice() else {
                return Err(not_checked("exists: the target is not a structure"));
            };
            let cty = self
                .env
                .instantiate_const_type(ctor, &levels)
                .ok_or_else(|| not_checked(format!("unknown constructor {ctor}")))?;
            let k = self.count_binders(&goal, &cty);
            let (metas, concl) = self
                .telescope(&goal, &cty, k)
                .ok_or_else(|| not_checked("exists: cannot open the constructor"))?;
            let mut sol = HashMap::new();
            if !self.unify_target(&goal, &concl, &mut sol) {
                return Err(not_checked(
                    "exists: the constructor does not fit the target",
                ));
            }
            // The first argument the target does not determine is the witness.
            let slot = metas
                .iter()
                .find(|m| !sol.contains_key(&m.id))
                .ok_or_else(|| not_checked("exists: nothing to give a witness for"))?;
            let expected = apply_meta_assignments(&slot.ty, &sol);
            let el = self
                .elab
                .elab_term(&goal, witness, Some(&expected), source_of(node))
                .map_err(not_checked)?;
            sol.insert(slot.id, el.expr.clone());
            let rest = self.new_goals(&goal, &metas, &sol);
            let [next] = rest.as_slice() else {
                return Err(not_checked(
                    "exists: the constructor leaves more than one goal",
                ));
            };
            goal = next.clone();
        }
        // `try trivial`.
        let single = replace_main(state, vec![goal.clone()]);
        for attempt in [Self::tac_assumption, Self::tac_rfl, Self::tac_true] {
            if let Ok(done) = attempt(self, &single) {
                return Ok(done);
            }
        }
        Ok(single)
    }

    /// Closes a goal whose target is `True`.
    pub(super) fn tac_true(&mut self, state: &TacticState) -> LeafResult {
        let goal = main_goal(state)?;
        match whnf(self.env, goal, &goal.target) {
            Expr::Const(n, _) if n.to_string() == "True" => Ok(replace_main(state, Vec::new())),
            _ => Err(not_checked("the target is not True")),
        }
    }
}
