//! The leaf tactics of the traced evaluator: one tactic call on the current goals.
//!
//! The tactics whose behaviour the infoview shows in detail (new hypotheses, case tags, the
//! goals of `apply` / `refine` / `constructor`) are implemented here on the structured call
//! ([`super::leaf_tactics`]), with term arguments elaborated in the goal's local context. Every
//! other tactic goes to the leaf dispatcher [`crate::tactic::eval_tactic_leaf`] with the
//! tactic's source text (never to [`crate::tactic::eval_tactic`], which would hand a combinator
//! text back to the walker), but only when the tactic's name is on [`LEGACY_COMPARED`], the
//! dispatcher arms whose results were compared with real Lean's records (the step oracle fails
//! when a name of the list has no compared record). Every other tactic is the named outcome
//! `unsupported tactic: <name>` with the goals unchanged: the dispatcher's heuristic arms (`simp`
//! closing any goal from a hypothesis, `decide` on a proposition, `split` on `∧`, `funext` /
//! `ext` / `absurd` closing the goal, ...) differ from Lean (GK-B01) and are not shown as steps.
//! A listed tactic for which the dispatcher found nothing better than admitting the goal (several
//! arms fall back to `sorry`) is also `unsupported`.

use super::walker::{LeafError, StepCtx, Walker};
use crate::tactic::{eval_tactic_leaf, TacticError, TacticState};
use oxilean_parse::{TacticCall, TacticNode};
use std::cell::Cell;

thread_local! {
    /// How many goals the string dispatcher admitted with `sorry` on this thread.
    static ADMITTED: Cell<u64> = const { Cell::new(0) };
}

/// Counts a goal admitted by [`crate::tactic::tactic_sorry`].
pub(crate) fn count_admitted() {
    ADMITTED.with(|c| c.set(c.get() + 1));
}

fn admitted() -> u64 {
    ADMITTED.with(Cell::get)
}

/// The tactics whose own meaning is to admit the goal.
const ADMITTING: &[&str] = &["sorry", "admit"];

/// The leaf dispatcher's tactics whose results equal real Lean's records on the step fixtures
/// (`crates/oxilean-elab/tests/step_oracle.rs`, `every_steppable_tactic_is_compared`). A name is
/// added only together with fixtures whose Lean records it equals.
pub const LEGACY_COMPARED: &[&str] = &["contradiction", "exfalso"];

/// Every tactic name that can yield a step other than `unsupported tactic` (the structured table
/// [`super::leaf_tactics::STRUCTURED`] and [`LEGACY_COMPARED`]), sorted.
pub fn steppable_tactic_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = super::leaf_tactics::STRUCTURED
        .iter()
        .chain(LEGACY_COMPARED)
        .copied()
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

impl Walker<'_, '_> {
    /// Runs the tactic call `call` (written as `node`) on `state`.
    pub(super) fn leaf(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
        step: Option<&StepCtx>,
    ) -> Result<TacticState, LeafError> {
        if call.name == "exact" && super::faults::active(super::faults::TraceFault::ForgetExact) {
            return Err(LeafError::Tactic(TacticError::UnknownTactic(
                call.name.clone(),
            )));
        }
        if let Some(result) = self.structured(state, node, call, step) {
            return result;
        }
        self.fallback(state, node, call)
    }

    /// The leaf dispatcher on the tactic's text.
    pub(super) fn fallback(
        &mut self,
        state: &TacticState,
        node: &TacticNode,
        call: &TacticCall,
    ) -> Result<TacticState, LeafError> {
        if !LEGACY_COMPARED.contains(&call.name.as_str()) {
            return Err(LeafError::Tactic(TacticError::UnknownTactic(
                call.name.clone(),
            )));
        }
        let before = admitted();
        let result = match eval_tactic_leaf(state, &node.text, self.env) {
            Ok(result) => result,
            Err(e) if call.name == "contradiction" => {
                return Err(self
                    .contradiction_failure(state)
                    .unwrap_or_else(|| e.into()));
            }
            Err(e) => return Err(e.into()),
        };
        if admitted() > before && !ADMITTING.contains(&call.name.as_str()) {
            return Err(LeafError::Tactic(TacticError::UnknownTactic(
                call.name.clone(),
            )));
        }
        Ok(result)
    }
}
