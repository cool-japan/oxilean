//! The traced tactic evaluator.
//!
//! A `by` block of a declaration runs here step by step, on the tactic tree the parser builds
//! ([`oxilean_parse::TacticBlock`]). Every written tactic that runs becomes a [`TraceStep`](crate::tactic::trace::TraceStep): its
//! written path (the oracle's notion), span, text, tactic name, the goals before (the focused one
//! first) and after, or its error, and the time it took. The combinators (`;`, `<;>`, `·`,
//! `case`, `next`, `first`, `try`, `repeat`, `all_goals`, `any_goals`, parentheses) are steps
//! with their inner tactics as child steps; a `by` block nested in a term argument
//! (`exact ⟨by omega, by omega⟩`, `have h : p := by …`) hangs under the step whose term it is.
//!
//! - [`walker`](crate::tactic::trace::walker): the evaluator and its failure rules (Lean's: a failing step keeps its goals, the
//!   failure is reported at the nearest `by` / `·` / `case` / `next` and the goal admitted there,
//!   the enclosing sequence goes on);
//! - [`leaf`](crate::tactic::trace::leaf) and [`leaf_tactics`](crate::tactic::trace::leaf_tactics) (with `leaf_intro`, `leaf_apply`, `leaf_cases`,
//!   `leaf_misc`, `leaf_rw`, `leaf_induction`): the tactic calls, with term arguments elaborated through a
//!   [`term::TermElab`](crate::tactic::trace::term::TermElab) in the goal's local context; a call they do not structure goes to the
//!   leaf dispatcher [`crate::tactic::eval_tactic_leaf`];
//! - [`lineage`](crate::tactic::trace::lineage): stable goal keys ([`GoalKey`](crate::tactic::trace::GoalKey): declaration, step path, run, index) and parents;
//! - [`render`](crate::tactic::trace::render) and [`pp`](crate::tactic::trace::pp): goals printed as Lean's infoview prints them (named locals, `✝`
//!   names, notation with Lean's precedences, binders opened under their names);
//! - [`recorder`](crate::tactic::trace::recorder): the per-thread record of the steps of the declaration being elaborated;
//! - [`infos`](crate::tactic::trace::infos): the steps as `TacticInfo` nodes of an info tree;
//! - `faults`: planted faults for the gates (crate-private; public with the feature
//!   `planted-faults` only).
//!
//! [`crate::tactic::eval_tactic`] (a tactic given as text) runs its combinators on the
//! [`Walker`](crate::tactic::trace::Walker) too, without recording.
//!
//! An unknown tactic is the named outcome `unsupported tactic: <name>`: a failing step, counted,
//! never shown as a success or with invented goals.

pub(crate) mod faults;
pub(crate) mod hint_diff;
pub mod infos;
pub mod leaf;
mod leaf_alts;
mod leaf_apply;
mod leaf_cases;
mod leaf_distinct;
mod leaf_induction;
mod leaf_intro;
mod leaf_misc;
mod leaf_rw;
pub mod leaf_tactics;
mod leaf_trivial;
pub mod lineage;
pub mod pp;
pub mod recorder;
pub mod render;
pub mod term;
pub mod types;
pub mod walker;

#[cfg(any(test, feature = "planted-faults"))]
pub use faults::{with_fault, TraceFault};
pub use render::render_goal;
pub use term::{ElabTerm, NoTermElab, TermElab};
pub use types::*;
pub use walker::{BlockOutcome, Fail, Walker, BY_NOT_ELABORATED};
