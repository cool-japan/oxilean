//! [`eval_tactic`]: the tactic engine's entry for a tactic given as source text.
//!
//! The text is read as a `by` block by the tactic-block parser. One tactic call goes to the leaf
//! dispatcher [`eval_tactic_leaf`](crate::tactic::eval_tactic_leaf). Anything else (the combinators `first`, `try`,
//! `repeat`, `all_goals`, `any_goals`, `case`, `next`, `<;>`, `·`, parentheses, sequences) runs
//! on the traced evaluator [`Walker`](crate::tactic::trace::Walker), which owns every combinator and comes back
//! to the leaf dispatcher for each call, so each combinator has one implementation. The walker
//! runs here without a term elaborator ([`NoTermElab`](crate::tactic::trace::NoTermElab)), without recording steps
//! and without Lean's error recovery: the first failure is the result, as for a tactic run on
//! its own.
//!
//! A text the parser does not read as a tactic block goes to the leaf dispatcher by its first
//! word, as it always did. Either way a single tactic runs only when its name is one the traced
//! evaluator can show as a step (`trace::leaf::steppable_tactic_names`: the structured table and the
//! dispatcher arms compared with real Lean); any other name is `UnknownTactic` (GK-B01), so the
//! REPLs do not present the dispatcher's uncompared heuristics as results.

use super::trace::leaf::steppable_tactic_names;
use super::trace::{NoTermElab, StepErrorKind, Walker};
use super::types::{TacticError, TacticState};
use super::{eval_tactic_leaf, TacticResult};
use oxilean_parse::{Parser, SurfaceExpr, TacticKind};

/// Evaluates the tactic written as `tactic_ref` on `state` (see the module documentation).
pub fn eval_tactic(
    state: &TacticState,
    tactic_ref: &str,
    env: &oxilean_kernel::Environment,
) -> TacticResult {
    let text = tactic_ref.trim();
    let source = format!("by {text}");
    let mut parser = Parser::from_source(&source);
    let block = match parser.parse_expr() {
        Ok(expr) if parser.is_eof() => match expr.value {
            SurfaceExpr::ByTactic(block) => Some(block),
            _ => None,
        },
        _ => None,
    };
    let Some(block) = block else {
        return single_call(state, text, env);
    };
    if let [only] = block.seq.items.as_slice() {
        if matches!(only.kind, TacticKind::Call(_)) {
            return single_call(state, text, env);
        }
    }
    let mut elab = NoTermElab::default();
    let mut walker = Walker::new(env, &mut elab, String::new());
    walker.recover = false;
    walker.err_to_sorry = false;
    walker.record = false;
    walker
        .run_seq(state.clone(), &block.seq)
        .map_err(|fail| match fail.kind {
            StepErrorKind::Unsupported(name) => TacticError::UnknownTactic(name),
            StepErrorKind::Failed(_)
            | StepErrorKind::UnsolvedGoals(_)
            | StepErrorKind::NotChecked(_) => TacticError::InvalidArg(fail.message),
        })
}

/// Whether `text` is one tactic call (or not a tactic block the parser reads), which
/// [`eval_tactic`] hands to the leaf dispatcher, rather than a combinator for the walker.
pub(crate) fn is_single_call(text: &str) -> bool {
    let source = format!("by {}", text.trim());
    let mut parser = Parser::from_source(&source);
    match parser.parse_expr() {
        Ok(expr) if parser.is_eof() => match expr.value {
            SurfaceExpr::ByTactic(block) => matches!(
                block.seq.items.as_slice(),
                [only] if matches!(only.kind, TacticKind::Call(_))
            ),
            _ => true,
        },
        _ => true,
    }
}

/// One tactic call written as `text`: the leaf dispatcher, when its name is steppable.
fn single_call(state: &TacticState, text: &str, env: &oxilean_kernel::Environment) -> TacticResult {
    let name = text.split(char::is_whitespace).next().unwrap_or_default();
    if !steppable_tactic_names().contains(&name) {
        return Err(TacticError::UnknownTactic(name.to_string()));
    }
    eval_tactic_leaf(state, text, env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tactic::Goal;
    use oxilean_kernel::{Environment, Expr, FVarId, Name, Node};

    fn prop_goals(targets: &[Expr]) -> TacticState {
        let mut state = TacticState::new();
        for (i, t) in targets.iter().enumerate() {
            let mut g = Goal::new(Name::str(&format!("g{i}")), t.clone());
            g.add_local(Name::str("hp"), FVarId(1), Expr::FVar(FVarId(10)));
            state.add_goal(g);
        }
        state
    }

    fn p() -> Expr {
        Expr::FVar(FVarId(10))
    }

    fn and(a: Expr, b: Expr) -> Expr {
        Expr::App(
            Node::new(Expr::App(
                Node::new(Expr::Const(Name::str("And"), vec![])),
                Node::new(a),
            )),
            Node::new(b),
        )
    }

    #[test]
    fn combinators_run_on_the_walker() {
        let env = Environment::new();
        // `first`: the failing alternative is skipped.
        let state = prop_goals(&[p()]);
        let done = eval_tactic(&state, "first | rfl | assumption", &env);
        assert!(done.is_ok_and(|s| s.is_complete()));
        // `try` keeps the goals of a failing tactic.
        let kept = eval_tactic(&state, "try rfl", &env);
        assert!(kept.is_ok_and(|s| s.num_goals() == 1));
        // `all_goals` on every goal; `<;>` on the goals of its left side.
        let two = prop_goals(&[p(), p()]);
        let all = eval_tactic(&two, "all_goals assumption", &env);
        assert!(all.is_ok_and(|s| s.is_complete()));
        let seq = eval_tactic(&two, "assumption; assumption", &env);
        assert!(seq.is_ok_and(|s| s.is_complete()));
        // A failing `first` is an error.
        let failed = eval_tactic(&state, "first | rfl | rfl", &env);
        assert!(failed.is_err());
        // An unknown tactic inside a combinator is the named outcome, which `try` does not catch
        // (OxiLean cannot tell whether Lean's tactic fails: decision D1 of round 3).
        let unknown = eval_tactic(&state, "try (frobnicate; rfl)", &env);
        assert!(matches!(unknown, Err(TacticError::UnknownTactic(name)) if name == "frobnicate"));
        let unknown = eval_tactic(&state, "first | frobnicate | frobnicate", &env);
        assert!(matches!(unknown, Err(TacticError::UnknownTactic(name)) if name == "frobnicate"));
    }

    #[test]
    fn a_single_call_goes_to_the_leaf_dispatcher() {
        let env = Environment::new();
        let state = prop_goals(&[and(p(), p())]);
        let leaf = eval_tactic_leaf(&state, "constructor", &env).map(|s| s.num_goals());
        let entry = eval_tactic(&state, "constructor", &env).map(|s| s.num_goals());
        assert_eq!(leaf.ok(), entry.ok());
    }
}
