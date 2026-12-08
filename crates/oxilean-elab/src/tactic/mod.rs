//! Auto-generated module structure

/// Omega proof-term reconstruction from certificates.
pub mod proof_recon;

/// The string entry of the tactic engine: leaf tactics, or the traced evaluator for combinators.
pub mod eval_entry;
pub mod functions;
pub mod functions_2;
pub mod functions_3;
pub mod functions_4;
pub mod tacticerror_traits;
pub mod tacticregistry_traits;
pub mod tacticstate_traits;
/// The traced tactic evaluator: steps, goal keys, readable goals.
pub mod trace;
pub mod types;

/// Enhanced `decide` tactic — decides propositions via arithmetic, SAT, etc.
pub mod decide_enhanced;
/// `norm_cast` tactic — normalises coercions in goals and hypotheses.
pub mod norm_cast;

/// Integration tests for the tactic dispatcher.
#[cfg(test)]
pub mod dispatcher_tests;

// Re-export all types
pub use eval_entry::eval_tactic;
pub use functions::*;
pub use functions_2::*;
pub use functions_3::*;
pub use functions_4::*;
pub use tacticerror_traits::*;
pub use tacticregistry_traits::*;
pub use tacticstate_traits::*;
pub use types::*;
