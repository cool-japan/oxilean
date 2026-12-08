//! `intro`, `intros`, `rename_i`: binders of the target become named locals.
//!
//! The bound variable is instantiated with a fresh free variable that the goal records under the
//! local's name ([`Goal::add_local`]), so the target and later hypotheses print the name, never
//! a loose `#0`. As in Lean: `intro x` names the local `x`; `intro _` and `intro` without names
//! give the binder's name made inaccessible (`a✝`, `a` being the name of an arrow's binder);
//! `intros` without names introduces every binder the target shows (without unfolding
//! definitions), all inaccessible; `intro` unfolds the target to expose a binder (`¬p` is
//! `p → False`), `intros` does not.

use super::faults::{self, TraceFault};
use super::leaf_cases::{parse_patterns, RPat};
use super::leaf_tactics::{
    binder_base, main_goal, not_checked, replace_main, tokens, with_target, LeafResult,
};
use super::render;
use super::term;
use super::types::StepKind;
use super::walker::{StepCtx, Walker};
use crate::tactic::{Goal, TacticState};
use oxilean_kernel::{instantiate, Expr, Name};
use oxilean_parse::{Located, Span, TacticCall, TacticNode};

/// The tokens of the patterns of `intro`, one group per pattern: a single token, or a bracketed
/// group (`⟨a, b⟩`, `(h : p)`).
pub(super) fn pattern_groups<'a>(toks: &[&'a Located<String>]) -> Vec<Vec<&'a Located<String>>> {
    let mut groups = Vec::new();
    let mut current: Vec<&Located<String>> = Vec::new();
    let mut depth = 0i32;
    for t in toks {
        match t.value.as_str() {
            "⟨" | "(" | "[" | "{" => depth += 1,
            "⟩" | ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        current.push(t);
        if depth <= 0 {
            groups.push(std::mem::take(&mut current));
            depth = 0;
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

/// The character span `start..end` inside `node` (line and column of the node's start).
pub(super) fn sub_span(node: &TacticNode, start: usize, end: usize) -> Span {
    let mut span = node.span.clone();
    span.start = start.max(node.span.start);
    span.end = end.min(node.span.end).max(span.start);
    span
}

/// The source text of the character span `span` inside `node`.
pub(super) fn span_text(node: &TacticNode, span: &Span) -> String {
    node.text
        .chars()
        .skip(span.start.saturating_sub(node.span.start))
        .take(span.end.saturating_sub(span.start))
        .collect()
}

impl Walker<'_, '_> {
    /// The binder the target of `goal` opens: its name, domain and body; with `unfold`, after
    /// reducing the target to weak head normal form when it is not a binder.
    fn open_pi(&self, goal: &Goal, unfold: bool) -> Option<(Name, Expr, Expr)> {
        if let Expr::Pi(_, n, d, b) = &goal.target {
            return Some((n.clone(), (**d).clone(), (**b).clone()));
        }
        if !unfold {
            return None;
        }
        match term::whnf(self.env, goal, &goal.target) {
            Expr::Pi(_, n, d, b) => Some((n.clone(), (*d).clone(), (*b).clone())),
            _ => None,
        }
    }

    /// `goal` with one binder of its target introduced as the local `name` (the binder's name
    /// made inaccessible when `None`).
    pub(super) fn intro_one(
        &mut self,
        goal: &Goal,
        name: Option<String>,
        unfold: bool,
    ) -> Result<Goal, super::walker::LeafError> {
        let Some((binder, dom, body)) = self.open_pi(goal, unfold) else {
            // Lean's `introNImp` (`Lean/Meta/Tactic/Intro.lean:74`), through `throwTacticEx`.
            let message = format!(
                "Tactic `introN` failed: There are no additional binders or `let` bindings in \
                 the goal to introduce\n\n{}",
                render::render_goal(self.env, goal).pretty
            );
            return Err(self.shape_failure(
                crate::verdict::GoalShape::NoBinder,
                goal,
                &goal.target,
                message,
            ));
        };
        let local = name.unwrap_or_else(|| render::inaccessible(&binder_base(&binder)));
        let fvar = self.elab.fresh_fvar();
        let target = if faults::active(TraceFault::IntroWithoutInstantiation) {
            body
        } else {
            instantiate(&body, &Expr::FVar(fvar))
        };
        let mut g = with_target(goal, target);
        g.add_local(Name::str(local), fvar, term::head_beta(&dom));
        Ok(g)
    }

    /// `intro p₁ p₂ …` (names, `_`, anonymous-constructor patterns), or `intro` alone.
    ///
    /// As Lean's `evalIntro`, every pattern is a part of its own (a [`StepKind::Part`] step):
    /// the first from the keyword to the end of its pattern, the others the pattern alone, each
    /// with the goals before and after introducing it. `intro` without patterns has no part.
    pub(super) fn tac_intro(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
        step: Option<&StepCtx>,
    ) -> LeafResult {
        let goal = main_goal(state)?.clone();
        let toks = tokens(call);
        if toks.is_empty() {
            let g = self.intro_one(&goal, None, true)?;
            return Ok(replace_main(state, vec![g]));
        }
        let groups = pattern_groups(&toks);
        let merged = super::faults::active(super::faults::TraceFault::MergedIntroParts);
        let mut cur = state.clone();
        for (k, group) in groups.iter().enumerate() {
            let strings: Vec<String> = group.iter().map(|t| t.value.clone()).collect();
            let pat = match parse_patterns(&strings)
                .map_err(not_checked)?
                .into_iter()
                .next()
            {
                Some(p) => p,
                None => return Err(not_checked("intro: expected a pattern")),
            };
            let start = if k == 0 {
                node.span.start
            } else {
                group.first().map_or(node.span.start, |t| t.span.start)
            };
            let end = group.last().map_or(node.span.end, |t| t.span.end);
            if merged && k > 0 {
                let mut goals = self.intro_pattern(&cur, &pat)?;
                goals.append(&mut replace_main(&cur, Vec::new()).goals);
                cur = super::walker::with_goals(&cur, goals);
                continue;
            }
            let span = if merged {
                node.span.clone()
            } else {
                sub_span(node, start, end)
            };
            let text = span_text(node, &span);
            let open = self.open_within(
                step,
                StepKind::Part,
                ("intro", &text),
                &span,
                &cur.goals,
                Some(k),
            );
            let result = self.intro_pattern(&cur, &pat);
            match result {
                Ok(mut goals) => {
                    let mut after = replace_main(&cur, Vec::new()).goals;
                    goals.append(&mut after);
                    let mut next = super::walker::with_goals(&cur, goals);
                    let before = cur.goals.clone();
                    self.close_part(step, open, &before, &mut next.goals, k);
                    cur = next;
                }
                Err(e) => {
                    self.close_open(open, &cur.goals);
                    return Err(e);
                }
            }
        }
        Ok(cur)
    }

    /// The goals after introducing one pattern on the main goal of `state` (several when the
    /// pattern takes an inductive value apart).
    fn intro_pattern(
        &mut self,
        state: &TacticState,
        pat: &RPat,
    ) -> Result<Vec<Goal>, super::walker::LeafError> {
        let g = main_goal(state)?.clone();
        Ok(match pat {
            RPat::Name(n) => vec![self.intro_one(&g, Some(n.clone()), true)?],
            RPat::Wild => vec![self.intro_one(&g, None, true)?],
            other => {
                // A pattern: introduce the binder, then take it apart as `rcases` does.
                let introduced = self.intro_one(&g, None, true)?;
                let index = introduced.hypotheses.len().saturating_sub(1);
                self.destruct(&introduced, index, other, false)?
            }
        })
    }

    /// `intros` (every binder the target shows, inaccessible) or `intros x y` (that many, named).
    pub(super) fn tac_intros(&mut self, state: &TacticState, call: &TacticCall) -> LeafResult {
        let mut goal = main_goal(state)?.clone();
        let names: Vec<String> = tokens(call).iter().map(|t| t.value.clone()).collect();
        if names.is_empty() {
            while matches!(goal.target, Expr::Pi(..)) {
                goal = self.intro_one(&goal, None, false)?;
            }
        } else {
            for n in names {
                let name = (n != "_").then_some(n);
                goal = self.intro_one(&goal, name, true)?;
            }
        }
        Ok(replace_main(state, vec![goal]))
    }

    /// `rename_i x y`: the last inaccessible hypotheses get these names.
    pub(super) fn tac_rename_i(&mut self, state: &TacticState, call: &TacticCall) -> LeafResult {
        let goal = main_goal(state)?;
        let names: Vec<String> = tokens(call).iter().map(|t| t.value.clone()).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let renamed = super::walker::rename_inaccessible(goal, &refs);
        Ok(replace_main(state, vec![renamed]))
    }
}
