//! `cases`, `rcases`, `obtain`: a hypothesis of an inductive type split by its constructors.
//!
//! As Lean does (checked against the oracle records):
//! - one goal per constructor, in constructor order, tagged with the constructor's name (under
//!   the parent's tag);
//! - the split hypothesis is removed and the constructor's fields are appended as new locals,
//!   named as the user wrote (`cases h with | inl hp => …`, `rcases h with ⟨hp, hq⟩`) or, without
//!   a name or with `_`, the field's binder name made inaccessible (`h✝`, `right✝`);
//! - where the hypothesis stood for a variable of the target, the target (and the other
//!   hypotheses) get the constructor applied to the fields in its place;
//! - the alternatives of `cases … with` run on their constructor's goal, which they must close
//!   (a failure is reported there and the goal admitted, as at a `·`);
//! - `rcases` patterns: `⟨p₁, p₂, …⟩` (more patterns than fields nest to the right: `⟨n, hn, h⟩`
//!   on `∃ n, P n ∧ Q n`), `p₁ | p₂` (one per constructor), names, `_`, `-` (clear).

use super::leaf_misc::remove_hyp_at;
use super::leaf_tactics::{
    append_tag, binder_base, find_hyp, main_goal, not_checked, parse_between, replace_main,
    set_tag, source_of, tokens, with_target, LeafResult,
};
use super::render::{hyp_fvar, inaccessible, user_name};
use super::term::{head_beta, whnf};
use super::walker::{with_goals, LeafError, StepCtx, Walker};
use crate::tactic::{Goal, TacticState};
use oxilean_kernel::{abstract_expr, instantiate, Expr, FVarId, Name};
use oxilean_parse::{AltRhs, TacticArg, TacticCall, TacticNode};

/// An `rcases` pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RPat {
    /// A name for the local.
    Name(String),
    /// `_`: the local keeps an inaccessible name.
    Wild,
    /// `-`: the local is cleared.
    Clear,
    /// `⟨p₁, …⟩`: the fields of a one-constructor type.
    Tuple(Vec<RPat>),
    /// `p₁ | p₂ | …`: one pattern per constructor.
    Alts(Vec<RPat>),
}

fn parse_atom(toks: &[String], pos: &mut usize) -> Result<RPat, String> {
    let Some(tok) = toks.get(*pos) else {
        return Err("expected a pattern".to_string());
    };
    *pos += 1;
    match tok.as_str() {
        "⟨" => {
            let mut items = Vec::new();
            if toks.get(*pos).map(String::as_str) == Some("⟩") {
                *pos += 1;
                return Ok(RPat::Tuple(items));
            }
            loop {
                items.push(parse_alts(toks, pos)?);
                match toks.get(*pos).map(String::as_str) {
                    Some(",") => *pos += 1,
                    Some("⟩") => {
                        *pos += 1;
                        return Ok(RPat::Tuple(items));
                    }
                    _ => return Err("expected `,` or `⟩` in a pattern".to_string()),
                }
            }
        }
        "(" => {
            let inner = parse_alts(toks, pos)?;
            if toks.get(*pos).map(String::as_str) != Some(")") {
                return Err("expected `)` in a pattern".to_string());
            }
            *pos += 1;
            Ok(inner)
        }
        "_" => Ok(RPat::Wild),
        "-" => Ok(RPat::Clear),
        name if name
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_') =>
        {
            Ok(RPat::Name(name.to_string()))
        }
        other => Err(format!("unexpected `{other}` in a pattern")),
    }
}

fn parse_alts(toks: &[String], pos: &mut usize) -> Result<RPat, String> {
    let mut alts = vec![parse_atom(toks, pos)?];
    while toks.get(*pos).map(String::as_str) == Some("|") {
        *pos += 1;
        alts.push(parse_atom(toks, pos)?);
    }
    Ok(if alts.len() == 1 {
        alts.remove(0)
    } else {
        RPat::Alts(alts)
    })
}

/// The patterns of `intro p₁ p₂ …` (atoms side by side).
pub(super) fn parse_patterns(toks: &[String]) -> Result<Vec<RPat>, String> {
    let mut pos = 0;
    let mut out = Vec::new();
    while pos < toks.len() {
        out.push(parse_atom(toks, &mut pos)?);
    }
    Ok(out)
}

/// One `rcases` pattern (alternatives allowed at the top), the whole token list.
fn parse_pattern(toks: &[String]) -> Result<RPat, String> {
    let mut pos = 0;
    let pat = parse_alts(toks, &mut pos)?;
    if pos != toks.len() {
        return Err(format!("unexpected `{}` after a pattern", toks[pos]));
    }
    Ok(pat)
}

/// The goal of one constructor after a case split.
pub(super) struct CaseGoal {
    /// The constructor's last name component (`inl`).
    pub short: String,
    /// The goal: the split hypothesis removed, the fields appended.
    pub goal: Goal,
    /// The hypothesis indices of the fields in [`CaseGoal::goal`].
    pub fields: Vec<usize>,
}

/// `e` with the free variable `fvar` replaced by `value`.
pub(super) fn replace_fvar(e: &Expr, fvar: FVarId, value: &Expr) -> Expr {
    instantiate(&abstract_expr(e, fvar), value)
}

/// Renames the hypothesis at `index` of `goal` to `name` (the same free variable).
/// The value a case puts where the eliminated local stood: the constructor applied to its
/// fields, except that the zero case of `Nat` puts the literal `0` (Lean's `cases` and
/// `induction` on `Nat` go through `Nat.casesAuxOn` / `Nat.recAux`, whose zero case is stated
/// with `0`, `Init/Data/Nat/Basic.lean`; recorded with real Lean: `case zero ⊢ 0 = 0`). The
/// successor case keeps `Nat.succ m`.
pub(super) fn nat_case_value(value: Expr) -> Expr {
    match &value {
        Expr::Const(name, _) if *name == Name::str("Nat.zero") => {
            Expr::Lit(oxilean_kernel::Literal::nat(0))
        }
        _ => value,
    }
}

pub(super) fn rename_hyp(goal: &mut Goal, index: usize, name: &str) {
    let fvar = hyp_fvar(goal, index);
    let new = Name::str(name);
    let old = goal.hypotheses[index].0.clone();
    goal.hypotheses[index].0 = new.clone();
    if goal.local_ctx.len() == goal.hypotheses.len() {
        goal.local_ctx[index].0 = new.clone();
    } else if let Some(slot) = goal.local_ctx.iter_mut().rev().find(|(n, _, _)| *n == old) {
        slot.0 = new.clone();
    }
    if let Some(f) = fvar {
        goal.fvars.push((new, f));
    }
}

/// Whether the free variable `v` occurs in `e`.
fn occurs(e: &Expr, v: FVarId) -> bool {
    match e {
        Expr::FVar(x) => *x == v,
        Expr::App(f, a) => occurs(f, v) || occurs(a, v),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => occurs(t, v) || occurs(b, v),
        Expr::Let(_, t, val, b) => occurs(t, v) || occurs(val, v) || occurs(b, v),
        Expr::Proj(_, _, x) => occurs(x, v),
        _ => false,
    }
}

/// Moves the hypotheses at `fields` (the last ones of `goal`, in order) to `to`; returns their new
/// indices.
fn move_hyps_to(goal: &mut Goal, fields: &[usize], to: usize) -> Vec<usize> {
    let Some(&first) = fields.first() else {
        return Vec::new();
    };
    if first < to || first + fields.len() != goal.hypotheses.len() {
        return fields.to_vec();
    }
    let paired = goal.local_ctx.len() == goal.hypotheses.len();
    let moved: Vec<(Name, Expr)> = goal.hypotheses.drain(first..).collect();
    for (k, h) in moved.into_iter().enumerate() {
        goal.hypotheses.insert(to + k, h);
    }
    if paired {
        let moved: Vec<(Name, Expr, Option<Expr>)> = goal.local_ctx.drain(first..).collect();
        for (k, h) in moved.into_iter().enumerate() {
            goal.local_ctx.insert(to + k, h);
        }
    }
    (to..to + fields.len()).collect()
}

/// Lean's `cases` reverts the hypotheses that depend on the major premise (transitively,
/// `collectForwardDeps`) and introduces them again after the constructor's fields
/// (`Lean/Elab/Tactic/Induction.lean`, `generalizeTargets` and the alternative's `introN`):
/// in `g` (the major removed, the fields appended), the hypotheses of `goal` after `index` that
/// depend on it move behind the fields, in their order. Returns how many moved (each field
/// is that many places earlier).
fn move_dependents_after_fields(
    g: &mut Goal,
    goal: &Goal,
    index: usize,
    major: Option<FVarId>,
) -> usize {
    let Some(major) = major else {
        return 0;
    };
    let mut deps = vec![major];
    let mut dependent = vec![false; goal.hypotheses.len()];
    for (j, flag) in dependent.iter_mut().enumerate().skip(index + 1) {
        if deps.iter().any(|d| occurs(&goal.hypotheses[j].1, *d)) {
            if let Some(f) = hyp_fvar(goal, j) {
                deps.push(f);
            }
            *flag = true;
        }
    }
    let moved = dependent.iter().filter(|d| **d).count();
    if moved == 0 {
        return 0;
    }
    // Position `p` of `g` holds the hypothesis `p` of `goal` before `index`, `p + 1` from
    // `index` up to `kept` (the major is gone), and a field from `kept` on.
    let kept = goal.hypotheses.len() - 1;
    let is_dependent = |p: usize| p >= index && p < kept && dependent[p + 1];
    let order: Vec<usize> = (0..g.hypotheses.len())
        .filter(|p| !is_dependent(*p))
        .chain((0..g.hypotheses.len()).filter(|p| is_dependent(*p)))
        .collect();
    let paired = g.local_ctx.len() == g.hypotheses.len();
    let hyps: Vec<(Name, Expr)> = order.iter().map(|p| g.hypotheses[*p].clone()).collect();
    g.hypotheses = hyps;
    if paired {
        let ctx: Vec<(Name, Expr, Option<Expr>)> =
            order.iter().map(|p| g.local_ctx[*p].clone()).collect();
        g.local_ctx = ctx;
    }
    moved
}

impl Walker<'_, '_> {
    /// Splits the hypothesis at `index` of `goal` by the constructors of its type.
    /// Lean's `getInductiveValFromMajor` (`Lean/Elab/Tactic/Induction.lean:770-789`) on a major
    /// premise whose type (`reduced`, in weak head normal form) is no inductive type: certified
    /// on a rigid type (see [`Walker::shape_failure`]), with Lean's explanation and goal.
    fn not_inductive_major(&self, goal: &Goal, hyp_ty: &Expr, reduced: &Expr) -> LeafError {
        let printed = super::render::print_in_goal(self.env, goal, reduced);
        let mut hint = "\n\nExplanation: the `cases` tactic is for constructor-based reasoning as \
                        well as for applying custom cases principles with a 'using' clause or a \
                        registered '@[cases_eliminator]' theorem. The above type neither is an \
                        inductive type nor has a registered theorem."
            .to_string();
        match reduced {
            Expr::Sort(l) if l.is_zero() => hint.push_str(
                "\n\nConsider using the 'by_cases' tactic, which does true/false reasoning for \
                 propositions.",
            ),
            Expr::Sort(l) if *l == oxilean_kernel::Level::succ(oxilean_kernel::Level::zero()) => {
                hint.push_str(
                    "\n\nType universes are not inductive types, and type-constructor-based \
                     reasoning is not possible. This is a strong limitation. According to Lean's \
                     underlying theory, the only provable distinguishing feature of types is \
                     their cardinalities.",
                )
            }
            _ => {}
        }
        let message = format!(
            "Tactic `cases` failed: major premise type is not an inductive type\n  {printed}{hint}\n\n{}",
            super::render::render_goal(self.env, goal).pretty
        );
        self.shape_failure(
            crate::verdict::GoalShape::NotInductive,
            goal,
            hyp_ty,
            message,
        )
    }

    /// `cases_tactic`: the call is Lean's `cases` itself, whose message on a major premise of
    /// no inductive type is certified; for `rcases` / `obtain` and patterns the step is not
    /// checked.
    pub(super) fn case_split(
        &mut self,
        goal: &Goal,
        index: usize,
        cases_tactic: bool,
    ) -> Result<Vec<CaseGoal>, LeafError> {
        let (hyp_name, hyp_ty) = goal.hypotheses[index].clone();
        let ty = whnf(self.env, goal, &hyp_ty);
        let mut args = Vec::new();
        let mut head = &ty;
        while let Expr::App(f, a) = head {
            args.push((**a).clone());
            head = f;
        }
        args.reverse();
        let ival = match head {
            Expr::Const(ind, _) => self.env.get_inductive_val(ind),
            _ => None,
        };
        let (Expr::Const(ind, levels), Some(ival)) = (head, ival) else {
            if !cases_tactic {
                return Err(not_checked(format!(
                    "tactic 'cases' failed, `{hyp_name}` is not an inductive datatype"
                )));
            }
            return Err(self.not_inductive_major(goal, &hyp_ty, &ty));
        };
        let num_params = ival.num_params as usize;
        if ival.num_indices > 0 {
            if ind.to_string() == "Eq" && args.len() == 3 {
                if let Some(case) = self.eq_case(goal, index, &args[1], &args[2]) {
                    return Ok(vec![case]);
                }
            }
            // The named outcome (GK-B04): Lean's index unification is not ported.
            return Err(LeafError::Tactic(
                crate::tactic::TacticError::UnknownTactic(format!(
                    "cases on the indexed family {ind}"
                )),
            ));
        }
        let ctors = ival.ctors.clone();
        let params: Vec<Expr> = args.iter().take(num_params).cloned().collect();
        let hyp_fvar_id = hyp_fvar(goal, index);
        let parent = user_name(goal);
        let mut out = Vec::new();
        for ctor in ctors {
            let mut cur = self
                .env
                .instantiate_const_type(&ctor, levels)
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
                value = Expr::App(
                    oxilean_kernel::Node::new(value),
                    oxilean_kernel::Node::new(p.clone()),
                );
            }
            let mut g = with_target(goal, goal.target.clone());
            remove_hyp_at(&mut g, index);
            let mut fields = Vec::new();
            while let Expr::Pi(_, name, dom, body) = cur.clone() {
                let fvar = self.elab.fresh_fvar();
                g.add_local(
                    Name::str(inaccessible(&binder_base(&name))),
                    fvar,
                    head_beta(&dom),
                );
                fields.push(g.hypotheses.len() - 1);
                value = Expr::App(
                    oxilean_kernel::Node::new(value),
                    oxilean_kernel::Node::new(Expr::FVar(fvar)),
                );
                cur = instantiate(&body, &Expr::FVar(fvar));
            }
            if cases_tactic {
                let moved = move_dependents_after_fields(&mut g, goal, index, hyp_fvar_id);
                for f in fields.iter_mut() {
                    *f -= moved;
                }
            }
            let value = nat_case_value(value);
            if let Some(h) = hyp_fvar_id {
                g.target = replace_fvar(&g.target, h, &value);
                for (_, t) in g.hypotheses.iter_mut() {
                    *t = replace_fvar(t, h, &value);
                }
                for (_, t, _) in g.local_ctx.iter_mut() {
                    *t = replace_fvar(t, h, &value);
                }
            }
            let short = ctor
                .to_string()
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_string();
            set_tag(&mut g, append_tag(parent.as_deref(), Some(&short)));
            out.push(CaseGoal {
                short,
                goal: g,
                fields,
            });
        }
        Ok(out)
    }

    /// `cases h` with `h : a = b` (Lean's `Eq.casesOn` with its index unified): when `b` is a
    /// local not occurring in `a`, `b` is replaced by `a` everywhere and removed (else, when `a`
    /// is such a local, `a` by `b`); `h` is removed and the goal is tagged `refl`. `None` when
    /// neither side is a local (Lean would unify further).
    fn eq_case(&mut self, goal: &Goal, index: usize, a: &Expr, b: &Expr) -> Option<CaseGoal> {
        let (var, value) = match (b, a) {
            (Expr::FVar(v), other) if !occurs(other, *v) => (*v, a.clone()),
            (other, Expr::FVar(v)) if !occurs(other, *v) => (*v, b.clone()),
            _ => return None,
        };
        let var_index = goal
            .hypotheses
            .iter()
            .enumerate()
            .position(|(i, _)| hyp_fvar(goal, i) == Some(var))?;
        let mut g = with_target(goal, goal.target.clone());
        // Remove `h` first, then the variable (the higher index first keeps the other valid).
        let (first, second) = if index > var_index {
            (index, var_index)
        } else {
            (var_index, index)
        };
        remove_hyp_at(&mut g, first);
        remove_hyp_at(&mut g, second);
        g.target = replace_fvar(&g.target, var, &value);
        for (_, t) in g.hypotheses.iter_mut() {
            *t = replace_fvar(t, var, &value);
        }
        for (_, t, _) in g.local_ctx.iter_mut() {
            *t = replace_fvar(t, var, &value);
        }
        let parent = user_name(goal);
        set_tag(&mut g, append_tag(parent.as_deref(), Some("refl")));
        Some(CaseGoal {
            short: "refl".to_string(),
            goal: g,
            fields: Vec::new(),
        })
    }

    /// Takes the hypothesis at `index` of `goal` apart by the `rcases` pattern `pat`. The new
    /// fields are appended to the context (Lean's `cases` on the hypothesis) or, when `in_place`
    /// (a field of an enclosing pattern), put where the hypothesis stood: Lean's `rcases` /
    /// `intro ⟨…⟩` leave the locals in the order of the pattern's names (`⟨⟨hp, hq⟩, hr⟩` gives
    /// `hp hq hr`, GK-B02).
    pub(super) fn destruct(
        &mut self,
        goal: &Goal,
        index: usize,
        pat: &RPat,
        in_place: bool,
    ) -> Result<Vec<Goal>, LeafError> {
        match pat {
            RPat::Name(n) => {
                let mut g = goal.clone();
                rename_hyp(&mut g, index, n);
                Ok(vec![g])
            }
            RPat::Wild => Ok(vec![goal.clone()]),
            RPat::Clear => {
                let mut g = goal.clone();
                remove_hyp_at(&mut g, index);
                Ok(vec![g])
            }
            RPat::Tuple(items) => {
                let cases = self.case_split_at(goal, index, in_place)?;
                let [case] = cases.as_slice() else {
                    return Err(not_checked(format!(
                        "rcases: ⟨…⟩ needs a type with one constructor, `{}` has {}",
                        goal.hypotheses[index].0,
                        cases.len()
                    )));
                };
                let mut g = case.goal.clone();
                // The single goal of a one-constructor split keeps the parent's tag.
                g.tag = goal.tag.clone();
                self.name_fields(g, &case.fields, items)
            }
            RPat::Alts(alts) => {
                let cases = self.case_split_at(goal, index, in_place)?;
                // Lean's `rcases`: surplus alternatives go to the last constructor
                // (`hp | hq | hr` on `p ∨ q ∨ r` = `hp | (hq | hr)`), missing ones are `_`.
                let mut per_case: Vec<RPat> = Vec::with_capacity(cases.len());
                for i in 0..cases.len() {
                    if i + 1 == cases.len() && alts.len() > cases.len() {
                        per_case.push(RPat::Alts(alts[i..].to_vec()));
                    } else {
                        per_case.push(alts.get(i).cloned().unwrap_or(RPat::Wild));
                    }
                }
                let mut out = Vec::new();
                for (case, alt) in cases.iter().zip(&per_case) {
                    let items = match alt {
                        RPat::Tuple(items) => items.clone(),
                        other => vec![other.clone()],
                    };
                    out.extend(self.name_fields(case.goal.clone(), &case.fields, &items)?);
                }
                Ok(out)
            }
        }
    }

    /// Applies `items` to the fields (hypothesis indices `fields`) of `goal`: more items than
    /// fields nest into the last field (`⟨a, b, c⟩` = `⟨a, ⟨b, c⟩⟩`), fewer leave the rest
    /// inaccessible. Names first, then the nested patterns (from the last field backwards, so
    /// the indices of the earlier fields stay valid).
    fn name_fields(
        &mut self,
        goal: Goal,
        fields: &[usize],
        items: &[RPat],
    ) -> Result<Vec<Goal>, LeafError> {
        let mut pats: Vec<RPat> = Vec::with_capacity(fields.len());
        for (i, _) in fields.iter().enumerate() {
            if i + 1 == fields.len() && items.len() > fields.len() {
                pats.push(RPat::Tuple(items[i..].to_vec()));
            } else {
                pats.push(items.get(i).cloned().unwrap_or(RPat::Wild));
            }
        }
        let mut g = goal;
        for (field, pat) in fields.iter().zip(&pats) {
            if let RPat::Name(n) = pat {
                rename_hyp(&mut g, *field, n);
            }
        }
        let mut goals = vec![g];
        for (field, pat) in fields.iter().zip(&pats).rev() {
            if matches!(pat, RPat::Name(_) | RPat::Wild) {
                continue;
            }
            let mut next = Vec::new();
            for g in goals {
                next.extend(self.destruct(&g, *field, pat, true)?);
            }
            goals = next;
        }
        Ok(goals)
    }

    /// [`Self::case_split`], with the fields moved to `index` when `in_place`.
    fn case_split_at(
        &mut self,
        goal: &Goal,
        index: usize,
        in_place: bool,
    ) -> Result<Vec<CaseGoal>, LeafError> {
        let mut cases = self.case_split(goal, index, false)?;
        if in_place {
            for case in &mut cases {
                case.fields = move_hyps_to(&mut case.goal, &case.fields, index);
            }
        }
        Ok(cases)
    }

    /// `cases h` and `cases h with | ctor x y => tacs …`.
    pub(super) fn tac_cases(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
        step: Option<&StepCtx>,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let toks = tokens(call);
        let target = toks
            .first()
            .map(|t| t.value.clone())
            .ok_or_else(|| not_checked("cases: expected a hypothesis"))?;
        if toks.len() > 1 && toks[1].value != "with" {
            return Err(not_checked(
                "cases: only a hypothesis name is supported as the target",
            ));
        }
        let index = find_hyp(&goal, &target)
            .ok_or_else(|| not_checked(format!("unknown identifier '{target}'")))?;
        let cases = self.case_split(&goal, index, true)?;
        let alts = super::leaf_alts::alternatives(call);
        let rest: Vec<Goal> = state.goals.iter().skip(1).cloned().collect();
        if alts.is_empty() {
            let mut goals: Vec<Goal> = cases.into_iter().map(|c| c.goal).collect();
            goals.extend(rest);
            return Ok(with_goals(state, goals));
        }
        let ctors: Vec<String> = cases.iter().map(|c| c.short.clone()).collect();
        self.run_alts(state, node, call, step, &ctors, |w, i, alt| {
            let names: Vec<RPat> = alt
                .lhs
                .iter()
                .skip(1)
                .map(|t| {
                    if t.value == "_" {
                        RPat::Wild
                    } else {
                        RPat::Name(t.value.clone())
                    }
                })
                .collect();
            let case = &cases[i];
            w.name_fields(case.goal.clone(), &case.fields, &names)
        })
    }

    /// `rcases h with pat` (or `rcases h`: one goal per constructor, fields inaccessible).
    pub(super) fn tac_rcases(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let toks: Vec<String> = tokens(call).iter().map(|t| t.value.clone()).collect();
        let with = toks.iter().position(|t| t == "with");
        let subject: Vec<String> = toks[..with.unwrap_or(toks.len())].to_vec();
        let pat = match with {
            Some(w) => parse_pattern(&toks[w + 1..]).map_err(not_checked)?,
            None => RPat::Wild,
        };
        let call_toks = tokens(call);
        let start = call_toks.first().map_or(node.span.end, |t| t.span.start);
        let end = with.map_or(node.span.end, |w| call_toks[w].span.start);
        let (g, index) = self.subject_from(&goal, node, &subject, (start, end))?;
        let goals = match pat {
            RPat::Wild => self
                .case_split(&g, index, false)?
                .into_iter()
                .map(|c| c.goal)
                .collect(),
            other => self.destruct(&g, index, &other, false)?,
        };
        Ok(replace_main(state, goals))
    }

    /// `obtain pat := e`.
    pub(super) fn tac_obtain(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let toks = tokens(call);
        let assign = toks
            .iter()
            .position(|t| t.value == ":=")
            .ok_or_else(|| not_checked("obtain: expected `:=`"))?;
        let pat_toks: Vec<String> = toks[..assign].iter().map(|t| t.value.clone()).collect();
        let pat = parse_pattern(&pat_toks).map_err(not_checked)?;
        let subject: Vec<String> = toks[assign + 1..].iter().map(|t| t.value.clone()).collect();
        let start = toks[assign].span.end;
        let (g, index) = self.subject_from(&goal, node, &subject, (start, node.span.end))?;
        let goals = self.destruct(&g, index, &pat, false)?;
        Ok(replace_main(state, goals))
    }

    /// The local `rcases` / `obtain` takes apart: a hypothesis named by the subject tokens, or
    /// the term they spell (between character offsets `start` and `end`) added as a new local.
    fn subject_from(
        &mut self,
        goal: &Goal,
        node: &TacticNode,
        subject: &[String],
        span: (usize, usize),
    ) -> Result<(Goal, usize), LeafError> {
        if let [name] = subject {
            if let Some(index) = find_hyp(goal, name) {
                return Ok((goal.clone(), index));
            }
        }
        self.term_as_local(goal, node, span)
    }

    /// `have ⟨p₁, …⟩ := e`: Lean's `have` with a pattern is `match e with | ⟨p₁, …⟩ => …`, so a
    /// hypothesis `e` is kept and the pattern's locals follow it (`have ⟨_, hq⟩ := h` gives
    /// `h left✝ hq`).
    pub(super) fn tac_have_pattern(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let toks = tokens(call);
        let assign = toks
            .iter()
            .position(|t| t.value == ":=")
            .ok_or_else(|| not_checked("have: expected `:=` after the pattern"))?;
        let pat_toks: Vec<String> = toks[..assign].iter().map(|t| t.value.clone()).collect();
        let pat = parse_pattern(&pat_toks).map_err(not_checked)?;
        let start = toks[assign].span.end;
        let (g, index) = self.term_as_local(&goal, node, (start, node.span.end))?;
        let goals = self.destruct(&g, index, &pat, false)?;
        Ok(replace_main(state, goals))
    }

    /// The term between character offsets `start` and `end` of `node` added to `goal` as a new
    /// inaccessible local; returns the goal and the local's index.
    fn term_as_local(
        &mut self,
        goal: &Goal,
        node: &TacticNode,
        (start, end): (usize, usize),
    ) -> Result<(Goal, usize), LeafError> {
        let term = parse_between(node, start, end)?;
        let el = self
            .elab
            .elab_term(goal, &term, None, source_of(node))
            .map_err(not_checked)?;
        let ty = el
            .ty
            .clone()
            .ok_or_else(|| not_checked("rcases: cannot infer the type of the term"))?;
        let fvar = self.elab.fresh_fvar();
        let mut g = with_target(goal, goal.target.clone());
        g.add_local(Name::str(inaccessible("h")), fvar, ty);
        let index = g.hypotheses.len() - 1;
        Ok((g, index))
    }
}
