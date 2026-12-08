//! `induction x` and `induction x with | ctor a b ih => tacs …` on a local `x` of an inductive
//! type without indices.
//!
//! As real Lean (v4.37) shows it (checked with the guarded Lean on `induction n` / `induction xs`
//! over `Nat` and `List`, with and without a dependent hypothesis, with and without `with`):
//! - one goal per constructor, in constructor order, tagged with the constructor's short name
//!   under the parent's tag (`zero`, `succ`; `nil`, `cons`);
//! - `x` is removed; the hypotheses that depend on it (directly or through another such
//!   hypothesis) are reverted, and come back after the new locals, under their own names, with
//!   `x` replaced by the constructor applied to its fields (`h : p (n✝ + 1)`);
//! - the new locals are the constructor's fields, then one induction hypothesis per recursive
//!   field, all inaccessible: named after the eliminator's binders (`head✝ tail✝ tail_ih✝` for
//!   `List.rec`; `Nat`'s eliminator has `(n : Nat) → motive n → motive (n + 1)`, so `n✝ a✝`), or
//!   as the alternative names them (`| succ k ih`: fields first, then hypotheses);
//! - the induction hypothesis of a recursive field `r` is the target with `x := r`, generalized
//!   over the reverted hypotheses (`a✝ : p n✝ → q n✝`).
//!
//! The prelude has no `+`, so the successor case of `Nat` is stated with `Nat.succ n✝` where Lean
//! has `n✝ + 1` (the same term up to definitional unfolding; the targets print differently and
//! are not compared). `generalizing`, `using`, a target that is not a local, an indexed family
//! and a reflexive inductive (a recursive field under a binder) are the named outcome
//! `unsupported tactic: induction …`.

use super::leaf_cases::{rename_hyp, replace_fvar};
use super::leaf_misc::remove_hyp_at;
use super::leaf_tactics::{
    append_tag, binder_base, find_hyp, main_goal, not_checked, set_tag, tokens, with_target,
    LeafResult,
};
use super::render::{hyp_fvar, inaccessible, user_name};
use super::term::{head_beta, whnf};
use super::walker::{with_goals, LeafError, StepCtx, Walker};
use crate::tactic::{Goal, TacticError, TacticState};
use oxilean_kernel::{abstract_expr, instantiate, BinderInfo, Expr, FVarId, Name, Node};
use oxilean_parse::{TacticCall, TacticNode};

/// The named outcome for a form of `induction` the engine does not handle.
fn unsupported(what: &str) -> LeafError {
    LeafError::Tactic(TacticError::UnknownTactic(format!("induction {what}")))
}

fn mentions(e: &Expr, fvar: FVarId) -> bool {
    match e {
        Expr::FVar(f) => *f == fvar,
        Expr::App(f, a) => mentions(f, fvar) || mentions(a, fvar),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => mentions(t, fvar) || mentions(b, fvar),
        Expr::Let(_, t, v, b) => mentions(t, fvar) || mentions(v, fvar) || mentions(b, fvar),
        Expr::Proj(_, _, x) => mentions(x, fvar),
        _ => false,
    }
}

fn app(f: Expr, a: Expr) -> Expr {
    Expr::App(Node::new(f), Node::new(a))
}

fn head_and_args(e: &Expr) -> (&Expr, Vec<Expr>) {
    let mut args = Vec::new();
    let mut head = e;
    while let Expr::App(f, a) = head {
        args.push((**a).clone());
        head = f;
    }
    args.reverse();
    (head, args)
}

/// A reverted hypothesis: its name, free variable and type.
struct Reverted {
    name: Name,
    fvar: FVarId,
    ty: Expr,
}

/// The goal of one constructor, with the hypothesis indices of its new locals in order (fields,
/// then induction hypotheses).
struct InductionGoal {
    short: String,
    goal: Goal,
    locals: Vec<usize>,
}

impl Walker<'_, '_> {
    /// The goals of `induction` on the hypothesis at `index` of `goal`.
    fn induction_goals(
        &mut self,
        goal: &Goal,
        index: usize,
    ) -> Result<Vec<InductionGoal>, LeafError> {
        let (x_name, x_ty) = goal.hypotheses[index].clone();
        let Some(x) = hyp_fvar(goal, index) else {
            return Err(unsupported("on a hypothesis without a free variable"));
        };
        let ty = whnf(self.env, goal, &x_ty);
        let (head, args) = head_and_args(&ty);
        let Expr::Const(ind, levels) = head else {
            return Err(not_checked(format!(
                "tactic 'induction' failed, `{x_name}` is not an inductive datatype"
            )));
        };
        let Some(ival) = self.env.get_inductive_val(ind) else {
            return Err(not_checked(format!(
                "tactic 'induction' failed, `{x_name}` is not an inductive datatype"
            )));
        };
        if ival.num_indices > 0 {
            return Err(unsupported("on an indexed family"));
        }
        let num_params = ival.num_params as usize;
        let params: Vec<Expr> = args.iter().take(num_params).cloned().collect();
        let ctors = ival.ctors.clone();
        let ind = ind.clone();
        let levels = levels.clone();
        let is_nat = ind == Name::str("Nat");
        // The hypotheses after `x` that depend on it (or on one that does), in context order.
        let mut reverted: Vec<(usize, Reverted)> = Vec::new();
        for (i, (name, hty)) in goal.hypotheses.iter().enumerate().skip(index + 1) {
            let Some(fv) = hyp_fvar(goal, i) else {
                continue;
            };
            let depends = mentions(hty, x) || reverted.iter().any(|(_, r)| mentions(hty, r.fvar));
            if depends {
                reverted.push((
                    i,
                    Reverted {
                        name: name.clone(),
                        fvar: fv,
                        ty: hty.clone(),
                    },
                ));
            }
        }
        let parent = user_name(goal);
        let mut out = Vec::new();
        for ctor in ctors {
            let mut cur = self
                .env
                .instantiate_const_type(&ctor, &levels)
                .ok_or_else(|| not_checked(format!("unknown constructor {ctor}")))?;
            let mut value = Expr::Const(ctor.clone(), levels.clone());
            for p in &params {
                if !matches!(cur, Expr::Pi(..)) {
                    cur = whnf(self.env, goal, &cur);
                }
                let Expr::Pi(_, _, _, body) = cur else {
                    return Err(not_checked(format!(
                        "constructor {ctor}: too few parameters"
                    )));
                };
                cur = instantiate(&body, p);
                value = app(value, p.clone());
            }
            // The goal without `x` and the reverted hypotheses (highest index first).
            let mut g = with_target(goal, goal.target.clone());
            for (i, _) in reverted.iter().rev() {
                remove_hyp_at(&mut g, *i);
            }
            remove_hyp_at(&mut g, index);
            let mut locals = Vec::new();
            let mut recursive: Vec<(FVarId, String)> = Vec::new();
            while let Expr::Pi(_, name, dom, body) = cur.clone() {
                let dom = head_beta(&dom);
                let fvar = self.elab.fresh_fvar();
                let base = if is_nat {
                    "n".to_string()
                } else {
                    binder_base(&name)
                };
                g.add_local(Name::str(inaccessible(&base)), fvar, dom.clone());
                locals.push(g.hypotheses.len() - 1);
                let field_ty = whnf(self.env, goal, &dom);
                if matches!(field_ty, Expr::Pi(..)) {
                    let (inner_head, _) = head_and_args(pi_body_end(&field_ty));
                    if matches!(inner_head, Expr::Const(n, _) if *n == ind) {
                        return Err(unsupported("on a reflexive inductive type"));
                    }
                }
                let (field_head, _) = head_and_args(&field_ty);
                if matches!(field_head, Expr::Const(n, _) if *n == ind) {
                    recursive.push((fvar, base));
                }
                value = app(value, Expr::FVar(fvar));
                cur = instantiate(&body, &Expr::FVar(fvar));
            }
            // One induction hypothesis per recursive field: the target at the field,
            // generalized over the reverted hypotheses.
            for (field, base) in &recursive {
                let mut ih = replace_fvar(&goal.target, x, &Expr::FVar(*field));
                let tys: Vec<Expr> = reverted
                    .iter()
                    .map(|(_, r)| replace_fvar(&r.ty, x, &Expr::FVar(*field)))
                    .collect();
                for ((_, r), rty) in reverted.iter().zip(tys).rev() {
                    ih = Expr::Pi(
                        BinderInfo::Default,
                        r.name.clone(),
                        Node::new(rty),
                        Node::new(abstract_expr(&ih, r.fvar)),
                    );
                }
                let ih_name = if is_nat {
                    "a".to_string()
                } else {
                    format!("{base}_ih")
                };
                let fvar = self.elab.fresh_fvar();
                g.add_local(Name::str(inaccessible(&ih_name)), fvar, ih);
                locals.push(g.hypotheses.len() - 1);
            }
            // The reverted hypotheses come back with `x` replaced by the constructor value.
            let value = super::leaf_cases::nat_case_value(value);
            let mut target = replace_fvar(&goal.target, x, &value);
            let mut renames: Vec<(FVarId, FVarId)> = Vec::new();
            for (_, r) in &reverted {
                let mut rty = replace_fvar(&r.ty, x, &value);
                for (old, new) in &renames {
                    rty = replace_fvar(&rty, *old, &Expr::FVar(*new));
                }
                let fvar = self.elab.fresh_fvar();
                g.add_local(r.name.clone(), fvar, rty);
                target = replace_fvar(&target, r.fvar, &Expr::FVar(fvar));
                renames.push((r.fvar, fvar));
            }
            g.target = target;
            let short = ctor
                .to_string()
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_string();
            set_tag(&mut g, append_tag(parent.as_deref(), Some(&short)));
            out.push(InductionGoal {
                short,
                goal: g,
                locals,
            });
        }
        Ok(out)
    }

    /// `induction x` and `induction x with | ctor names => tacs …`.
    pub(super) fn tac_induction(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
        step: Option<&StepCtx>,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let toks = tokens(call);
        let Some(target) = toks.first().map(|t| t.value.clone()) else {
            return Err(not_checked("induction: expected a term"));
        };
        for kw in ["generalizing", "using"] {
            if toks.iter().any(|t| t.value == kw) {
                return Err(unsupported(&format!("… {kw}")));
            }
        }
        if toks.len() > 1 && toks[1].value != "with" {
            return Err(unsupported("on a term that is not a local"));
        }
        let Some(index) = find_hyp(&goal, &target) else {
            return Err(unsupported("on a term that is not a local"));
        };
        let cases = self.induction_goals(&goal, index)?;
        let alts = super::leaf_alts::alternatives(call);
        let rest: Vec<Goal> = state.goals.iter().skip(1).cloned().collect();
        if alts.is_empty() {
            let mut goals: Vec<Goal> = cases.into_iter().map(|c| c.goal).collect();
            goals.extend(rest);
            return Ok(with_goals(state, goals));
        }
        if alts
            .iter()
            .any(|a| !matches!(a.rhs, oxilean_parse::AltRhs::Tactics(_)))
        {
            return Err(unsupported(
                "with an alternative that is not a tactic sequence",
            ));
        }
        let ctors: Vec<String> = cases.iter().map(|c| c.short.clone()).collect();
        self.run_alts(state, node, call, step, &ctors, |_, i, alt| {
            let case = &cases[i];
            let mut g = case.goal.clone();
            for (local, name) in case.locals.iter().zip(alt.lhs.iter().skip(1)) {
                if name.value != "_" {
                    rename_hyp(&mut g, *local, &name.value);
                }
            }
            Ok(vec![g])
        })
    }
}

/// The body of a chain of `Π` binders.
fn pi_body_end(e: &Expr) -> &Expr {
    let mut cur = e;
    while let Expr::Pi(_, _, _, b) = cur {
        cur = b;
    }
    cur
}

#[cfg(test)]
mod tests {
    use crate::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
    use crate::tactic::trace::{GoalView, TraceStep};

    /// The theorems checked with the guarded real Lean (v4.37, `trace_state` after `induction`);
    /// the Lean file and its output are kept with the step's handover notes (`ind1.lean` /
    /// `ind1.out` in the 1c work directory of the corpus handover), so the check can be rerun.
    const SRC: &str = "theorem t1 (p : Nat → Prop) (n : Nat) : p n := by\n  induction n\n  all_goals sorry\n\ntheorem t2 (p q : Nat → Prop) (n : Nat) (h : p n) (m : Nat) : q n := by\n  induction n\n  all_goals sorry\n\ntheorem t3 (α : Type) (p : List α → Prop) (xs : List α) : p xs := by\n  induction xs\n  all_goals sorry\n\ntheorem t4 (p : Nat → Prop) (n : Nat) : p n := by\n  induction n with\n  | zero => sorry\n  | succ k ih => sorry\n\ntheorem t5 (p : Nat → Prop) (h0 : p Nat.zero) (hs : ∀ (k : Nat), p k → p (Nat.succ k)) (n : Nat) : p n := by\n  induction n\n  · exact h0\n  · apply hs\n    assumption\n\ntheorem t6 (p : Prop) (n : Nat) (hp : p) : p := by\n  induction n\n  all_goals exact hp\n";

    fn steps() -> Vec<(String, TraceStep)> {
        let (mut env, _) = environment(EnvSetup::Prelude);
        let file = elaborate_source(SRC, &mut env, &FrontendOptions::default());
        let mut out = Vec::new();
        for d in &file.decls {
            if let Some(t) = &d.trace {
                for s in &t.steps {
                    out.push((t.decl.clone(), s.clone()));
                }
            }
        }
        out
    }

    fn hyp_ty(g: &GoalView, name: &str) -> Option<String> {
        g.hyps
            .iter()
            .find(|h| h.names.iter().any(|n| n == name))
            .map(|h| h.ty.clone())
    }

    /// (tag, hypothesis names, target) of `goals`.
    fn shape(goals: &[GoalView]) -> Vec<(Option<String>, Vec<String>, String)> {
        goals
            .iter()
            .map(|g| (g.user_name.clone(), g.hyp_names.clone(), g.target.clone()))
            .collect()
    }

    fn names(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn induction_goals_are_lean_s() {
        let steps = steps();
        let after = |decl: &str| -> Vec<GoalView> {
            steps
                .iter()
                .find(|(d, s)| d == decl && s.name == "induction")
                .map(|(_, s)| s.goals_after.clone())
                .unwrap_or_default()
        };
        let tag = |t: &str| Some(t.to_string());
        // Lean: `p 0` / `p (n✝ + 1)`; OxiLean states the successor case with `Nat.succ` (no `+`
        // in the prelude), so that target prints `n✝.succ`.
        let t1 = after("t1");
        assert_eq!(
            shape(&t1),
            vec![
                (tag("zero"), names(&["p"]), "p 0".to_string()),
                (
                    tag("succ"),
                    names(&["p", "n✝", "a✝"]),
                    "p n✝.succ".to_string()
                ),
            ]
        );
        assert_eq!(hyp_ty(&t1[1], "a✝").as_deref(), Some("p n✝"));
        // A hypothesis depending on `n` is reverted: the hypothesis generalizes over it and it
        // comes back last; `m` stays where it was.
        let t2 = after("t2");
        assert_eq!(
            shape(&t2)
                .into_iter()
                .map(|(t, h, _)| (t, h))
                .collect::<Vec<_>>(),
            vec![
                (tag("zero"), names(&["p", "q", "m", "h"])),
                (tag("succ"), names(&["p", "q", "m", "n✝", "a✝", "h"])),
            ]
        );
        assert_eq!(t2[0].target, "q 0");
        assert_eq!(hyp_ty(&t2[0], "h").as_deref(), Some("p 0"));
        assert_eq!(hyp_ty(&t2[1], "a✝").as_deref(), Some("p n✝ → q n✝"));
        let t3 = after("t3");
        assert_eq!(
            shape(&t3),
            vec![
                (tag("nil"), names(&["α", "p"]), "p []".to_string()),
                (
                    tag("cons"),
                    names(&["α", "p", "head✝", "tail✝", "tail_ih✝"]),
                    "p (head✝ :: tail✝)".to_string()
                ),
            ]
        );
        assert_eq!(hyp_ty(&t3[1], "tail_ih✝").as_deref(), Some("p tail✝"));
        // `with` names the fields, then the induction hypotheses.
        let alt_goals: Vec<GoalView> = steps
            .iter()
            .filter(|(d, s)| d == "t4" && s.name == "sorry")
            .filter_map(|(_, s)| s.goals_before.first().cloned())
            .collect();
        assert_eq!(
            shape(&alt_goals)
                .into_iter()
                .map(|(t, h, _)| (t, h))
                .collect::<Vec<_>>(),
            vec![
                (tag("zero"), names(&["p"])),
                (tag("succ"), names(&["p", "k", "ih"])),
            ]
        );
        assert_eq!(hyp_ty(&alt_goals[1], "ih").as_deref(), Some("p k"));
        // Lean accepts `t5`: no step fails.
        let errors: Vec<&str> = steps
            .iter()
            .filter(|(d, s)| d == "t5" && s.error.is_some())
            .map(|(_, s)| s.text.as_str())
            .collect();
        assert!(errors.is_empty(), "{errors:?}");
        let t6 = after("t6");
        assert_eq!(
            shape(&t6),
            vec![
                (tag("zero"), names(&["p", "hp"]), "p".to_string()),
                (
                    tag("succ"),
                    names(&["p", "hp", "n✝", "a✝"]),
                    "p".to_string()
                ),
            ]
        );
        assert_eq!(hyp_ty(&t6[1], "a✝").as_deref(), Some("p"));
    }
}
