//! `rw [r₁, ← r₂, …] (at h₁ h₂ ⊢)?` and `rewrite […]`, as Lean's `Lean.MVarId.rewrite` does
//! them (checked against real Lean):
//! - each rule is elaborated in the goal's context; its type, its leading `∀` binders opened with
//!   fresh metavariables, must be an equation `a = b` or an `a ↔ b` (`←` rewrites right to left);
//! - the first subterm of the target (pre-order, function before argument, as `kabstract` visits)
//!   that unifies with the left side fixes the metavariables, and every occurrence of that
//!   instance is replaced by the right side;
//! - no occurrence is the error `Tactic `rewrite` failed: Did not find an occurrence of the
//!   pattern`, with the pattern, the expression searched and the goal;
//! - the metavariables of the rule the occurrence leaves open are new goals after the main one
//!   (tagged with the binder's name when it has one);
//! - `rw` then tries `rfl` with reducible transparency on the main goal (here: the two sides
//!   syntactically equal up to the literal equations of `Nat`), `rewrite` does not.

use super::leaf_apply::ArgMeta;
use super::leaf_intro::{span_text, sub_span};
use super::leaf_tactics::{
    main_goal, not_checked, parse_between, set_tag, source_of, tokens, with_target, LeafResult,
};
use super::render::{is_inaccessible, render_goal};
use super::types::StepKind;
use super::walker::{LeafError, StepCtx, Walker};
use crate::tactic::{Goal, TacticState};
use crate::unify::{apply_meta_assignments, unify_meta_aware, MVAR_OFFSET};
use oxilean_kernel::{beta_normalize, instantiate, Expr, FVarId, Node};
use oxilean_parse::{TacticCall, TacticNode};
use std::collections::HashMap;

/// A rule of `rw [...]`: its character range in the source and the direction.
struct Rule {
    start: usize,
    end: usize,
    reverse: bool,
    /// The range of Lean's node for the rule: from its first token (`←` included) to the end of
    /// the comma after it, if any.
    part: (usize, usize),
}

/// The brackets of `rw [...]`: the character ranges of `[` and `]`.
struct Brackets {
    open: (usize, usize),
    close: (usize, usize),
}

/// Where `rw … at …` rewrites.
enum Location {
    /// The target only (no `at`).
    Target,
    /// The named hypotheses, and the target when `⊢` is among them.
    Some { hyps: Vec<String>, target: bool },
    /// `at *`.
    All,
}

fn spine(e: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref());
        cur = f.as_ref();
    }
    args.reverse();
    (cur, args)
}

fn has_loose(e: &Expr, depth: u32) -> bool {
    match e {
        Expr::BVar(i) => *i >= depth,
        Expr::App(a, b) => has_loose(a, depth) || has_loose(b, depth),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            has_loose(t, depth) || has_loose(b, depth + 1)
        }
        Expr::Let(_, t, v, b) => {
            has_loose(t, depth) || has_loose(v, depth) || has_loose(b, depth + 1)
        }
        Expr::Proj(_, _, x) => has_loose(x, depth),
        _ => false,
    }
}

/// The head of `e` and its number of arguments (`kabstract`'s head index).
fn head_index(e: &Expr) -> (Option<Expr>, usize) {
    let (head, args) = spine(e);
    let key = match head {
        Expr::Const(n, _) => Some(Expr::Const(n.clone(), Vec::new())),
        Expr::FVar(_) | Expr::Sort(_) | Expr::Lit(_) => Some(head.clone()),
        _ => None,
    };
    (key, args.len())
}

fn same_head(a: &(Option<Expr>, usize), b: &(Option<Expr>, usize)) -> bool {
    a.1 == b.1
        && match (&a.0, &b.0) {
            (Some(Expr::Const(x, _)), Some(Expr::Const(y, _))) => x == y,
            (Some(x), Some(y)) => x == y,
            _ => false,
        }
}

/// `kabstract`: every occurrence of the first instance of `pattern` in `e` replaced by a bound
/// variable (counted from `offset`); the metavariable solutions the instance fixed.
fn kabstract(
    e: &Expr,
    pattern: &Expr,
    key: &(Option<Expr>, usize),
    offset: u32,
    sol: &mut HashMap<u64, Expr>,
    found: &mut bool,
) -> Expr {
    if !has_loose(e, 0) && same_head(&head_index(e), key) {
        let mut trial = sol.clone();
        let target = if *found {
            apply_meta_assignments(pattern, sol)
        } else {
            pattern.clone()
        };
        if unify_meta_aware(&target, e, &mut trial).is_ok() {
            *sol = trial;
            *found = true;
            return Expr::BVar(offset);
        }
    }
    match e {
        Expr::App(f, a) => Expr::App(
            Node::new(kabstract(f, pattern, key, offset, sol, found)),
            Node::new(kabstract(a, pattern, key, offset, sol, found)),
        ),
        Expr::Lam(bi, n, t, b) => Expr::Lam(
            *bi,
            n.clone(),
            Node::new(kabstract(t, pattern, key, offset, sol, found)),
            Node::new(kabstract(b, pattern, key, offset + 1, sol, found)),
        ),
        Expr::Pi(bi, n, t, b) => Expr::Pi(
            *bi,
            n.clone(),
            Node::new(kabstract(t, pattern, key, offset, sol, found)),
            Node::new(kabstract(b, pattern, key, offset + 1, sol, found)),
        ),
        Expr::Let(n, t, v, b) => Expr::Let(
            n.clone(),
            Node::new(kabstract(t, pattern, key, offset, sol, found)),
            Node::new(kabstract(v, pattern, key, offset, sol, found)),
            Node::new(kabstract(b, pattern, key, offset + 1, sol, found)),
        ),
        Expr::Proj(s, i, x) => Expr::Proj(
            s.clone(),
            *i,
            Node::new(kabstract(x, pattern, key, offset, sol, found)),
        ),
        other => other.clone(),
    }
}

/// The two sides of an equation or an `↔`.
fn sides(e: &Expr) -> Option<(Expr, Expr)> {
    let (head, args) = spine(e);
    match head {
        Expr::Const(n, _) => match (n.to_string().as_str(), args.len()) {
            ("Eq", 3) => Some((args[1].clone(), args[2].clone())),
            ("Iff", 2) => Some((args[0].clone(), args[1].clone())),
            _ => None,
        },
        _ => None,
    }
}

/// The rules and the location of `rw` from its token arguments.
fn parse_rw(call: &TacticCall) -> Result<(Vec<Rule>, Brackets, Location), LeafError> {
    let toks = tokens(call);
    let open = toks
        .iter()
        .position(|t| t.value == "[")
        .ok_or_else(|| not_checked("rw: expected `[`"))?;
    let mut depth = 0i32;
    let mut close = None;
    let mut rules = Vec::new();
    let mut start = open + 1;
    for (i, t) in toks.iter().enumerate().skip(open) {
        match t.value.as_str() {
            "[" | "(" | "⟨" | "{" => depth += 1,
            "]" | ")" | "⟩" | "}" => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                }
            }
            "," if depth == 1 => {
                rules.push((start, i));
                start = i + 1;
            }
            _ => {}
        }
        if close.is_some() {
            break;
        }
    }
    let close = close.ok_or_else(|| not_checked("rw: expected `]`"))?;
    if start < close {
        rules.push((start, close));
    }
    let mut out = Vec::new();
    for (a, b) in rules {
        let comma = toks.get(b).filter(|t| t.value == ",");
        let part = (
            toks.get(a).map_or(0, |t| t.span.start),
            comma.map_or_else(|| toks[b - 1].span.end, |c| c.span.end),
        );
        let mut first = a;
        let reverse = matches!(
            toks.get(a).map(|t| t.value.as_str()),
            Some("←") | Some("<-")
        );
        if reverse {
            first += 1;
        }
        if first >= b {
            return Err(not_checked("rw: expected a term"));
        }
        out.push(Rule {
            start: toks[first].span.start,
            end: toks[b - 1].span.end,
            reverse,
            part,
        });
    }
    let brackets = Brackets {
        open: (toks[open].span.start, toks[open].span.end),
        close: (toks[close].span.start, toks[close].span.end),
    };
    let rest: Vec<&str> = toks[close + 1..].iter().map(|t| t.value.as_str()).collect();
    let location = match rest.split_first() {
        None => Location::Target,
        Some((&"at", names)) if names == ["*"] => Location::All,
        Some((&"at", names)) if !names.is_empty() => Location::Some {
            hyps: names
                .iter()
                .filter(|n| **n != "⊢")
                .map(|n| n.to_string())
                .collect(),
            target: names.contains(&"⊢"),
        },
        _ => return Err(not_checked("rw: unexpected tokens after the rules")),
    };
    Ok((out, brackets, location))
}

impl Walker<'_, '_> {
    /// `rw` (`close_rfl`) / `rewrite`.
    ///
    /// As Lean's `withRWRulesSeq` and the `rw` macro, the run has parts (each a
    /// [`StepKind::Part`] step with the goals before and after it): for a written `rewrite`, its
    /// head `rewrite [` (for `rw` that node's range is synthetic, so it has no step); one part per
    /// rule, from its first token to the comma after it; for `rw`, the closing `]`, which tries
    /// `rfl`.
    pub(super) fn tac_rewrite(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
        close_rfl: bool,
        step: Option<&StepCtx>,
    ) -> LeafResult {
        let (rules, brackets, location) = parse_rw(call)?;
        let mut index = 0;
        if !close_rfl {
            let span = sub_span(node, node.span.start, brackets.open.1);
            let text = span_text(node, &span);
            let open = self.open_within(
                step,
                StepKind::Part,
                ("rewrite", &text),
                &span,
                &state.goals,
                Some(index),
            );
            self.close_open(open, &state.goals);
            index += 1;
        }
        let mut cur = state.clone();
        let dropped = super::faults::active(super::faults::TraceFault::RwRulePartsDropped);
        for rule in &rules {
            if dropped {
                cur = self.rewrite_rule(&cur, node, rule, &location)?;
                index += 1;
                continue;
            }
            let span = sub_span(node, rule.part.0, rule.part.1);
            let text = span_text(node, &span);
            let open = self.open_within(
                step,
                StepKind::Part,
                ("rule", &text),
                &span,
                &cur.goals,
                Some(index),
            );
            match self.rewrite_rule(&cur, node, rule, &location) {
                Ok(mut next) => {
                    let before = cur.goals.clone();
                    self.close_part(step, open, &before, &mut next.goals, index);
                    cur = next;
                }
                Err(e) => {
                    self.close_open(open, &cur.goals);
                    return Err(e);
                }
            }
            index += 1;
        }
        if close_rfl {
            let span = sub_span(node, brackets.close.0, brackets.close.1);
            let open = self.open_within(
                step,
                StepKind::Part,
                ("rfl", "]"),
                &span,
                &cur.goals,
                Some(index),
            );
            let goal = main_goal(&cur)?.clone();
            let mut next = if rfl_reducible(&goal.target) {
                super::leaf_tactics::replace_main(&cur, Vec::new())
            } else {
                cur.clone()
            };
            let before = cur.goals.clone();
            self.close_part(step, open, &before, &mut next.goals, index);
            cur = next;
        }
        Ok(cur)
    }

    /// One rule of `rw` on the main goal of `state`: the rewritten goal, then the goals for the
    /// rule's arguments it left open, then the other goals.
    fn rewrite_rule(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        rule: &Rule,
        location: &Location,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let mut side: Vec<Goal> = Vec::new();
        {
            let term = parse_between(node, rule.start, rule.end)?;
            let el = self
                .elab
                .elab_term(&goal, &term, None, source_of(node))
                .map_err(not_checked)?;
            let ty = el
                .ty
                .clone()
                .ok_or_else(|| not_checked("rw: cannot infer the type of the rule"))?;
            let mut k = 0;
            let mut t = &ty;
            while let Expr::Pi(_, _, _, b) = t {
                k += 1;
                t = b;
            }
            let (metas, concl) = self
                .open_binders(&ty, k)
                .ok_or_else(|| not_checked("rw: cannot open the rule's binders"))?;
            let (lhs, rhs) = sides(&concl).ok_or_else(|| {
                not_checked(format!(
                    "Equality or iff proof expected\n  {}",
                    super::leaf_tactics::show_expr(self, &goal, &concl)
                ))
            })?;
            let (from, to) = if rule.reverse { (rhs, lhs) } else { (lhs, rhs) };
            let key = head_index(&from);
            let mut sol = HashMap::new();
            let mut places: Vec<Option<usize>> = Vec::new();
            match location {
                Location::Target => places.push(None),
                Location::All => {
                    places.extend((0..goal.hypotheses.len()).map(Some));
                    places.push(None);
                }
                Location::Some { hyps, target } => {
                    for h in hyps {
                        let index = super::leaf_tactics::find_hyp(&goal, h)
                            .ok_or_else(|| not_checked(format!("unknown hypothesis '{h}'")))?;
                        places.push(Some(index));
                    }
                    if *target {
                        places.push(None);
                    }
                }
            }
            let mut next = with_target(&goal, goal.target.clone());
            let mut any = false;
            for place in places {
                let expr = match place {
                    None => next.target.clone(),
                    Some(i) => next.hypotheses[i].1.clone(),
                };
                let mut found = false;
                let abstracted = kabstract(&expr, &from, &key, 0, &mut sol, &mut found);
                if !found {
                    if matches!(location, Location::All) {
                        continue;
                    }
                    return Err(not_checked(format!(
                        "Tactic `rewrite` failed: Did not find an occurrence of the pattern\n  {}\nin the target expression\n  {}\n\n{}",
                        super::leaf_tactics::show_expr(self, &goal, &apply_meta_assignments(&from, &sol)),
                        super::leaf_tactics::show_expr(self, &goal, &expr),
                        render_goal(self.env, &goal).pretty
                    )));
                }
                any = true;
                let replacement = apply_meta_assignments(&to, &sol);
                let rewritten = beta_normalize(&instantiate(&abstracted, &replacement));
                match place {
                    None => next.target = rewritten,
                    Some(i) => {
                        let name = next.hypotheses[i].0.clone();
                        next.hypotheses[i].1 = rewritten.clone();
                        if let Some(slot) =
                            next.local_ctx.iter_mut().rev().find(|(n, _, _)| *n == name)
                        {
                            slot.1 = rewritten;
                        }
                    }
                }
            }
            if !any {
                return Err(not_checked(
                    "Tactic `rewrite` failed: Did not find an occurrence of the pattern",
                ));
            }
            for m in metas.iter().filter(|m| !sol.contains_key(&m.id)) {
                let mut g = with_target(&goal, apply_meta_assignments(&m.ty, &sol));
                let name = m.name.to_string();
                let tag =
                    (!name.is_empty() && name != "_" && !is_inaccessible(&name)).then_some(name);
                set_tag(&mut g, tag);
                side.push(g);
            }
            let mut goals = vec![next];
            goals.extend(side);
            Ok(super::leaf_tactics::replace_main(state, goals))
        }
    }

    /// `ty` with its first `k` binders opened by fresh metavariables.
    fn open_binders(&mut self, ty: &Expr, k: usize) -> Option<(Vec<ArgMeta>, Expr)> {
        let mut cur = ty.clone();
        let mut metas = Vec::with_capacity(k);
        for _ in 0..k {
            let Expr::Pi(_, name, dom, body) = cur else {
                return None;
            };
            let id = self.elab.fresh_meta();
            metas.push(ArgMeta {
                id,
                ty: (*dom).clone(),
                name: name.clone(),
            });
            cur = instantiate(&body, &Expr::FVar(FVarId(MVAR_OFFSET + id)));
        }
        Some((metas, cur))
    }
}

/// `with_reducible rfl`: the two sides of the equation (or `↔`) are the same term, up to the
/// literal equations of `Nat` (`0` is `Nat.zero`, `n + 1` is `Nat.succ n`, which Lean's
/// `isDefEq` applies at every transparency: `Nat.zero = 0` closes after `rw`). Nothing else is
/// unfolded: closing more than Lean would hide Lean's "unsolved goals". No metavariable may be
/// assigned by the comparison.
fn rfl_reducible(target: &Expr) -> bool {
    match sides(target) {
        Some((a, b)) => {
            let mut assigned = HashMap::new();
            a == b || (unify_meta_aware(&a, &b, &mut assigned).is_ok() && assigned.is_empty())
        }
        None => false,
    }
}
