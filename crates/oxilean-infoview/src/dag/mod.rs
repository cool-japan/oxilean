//! The analyses of a traced declaration: the proof DAG ([`build_dag`]), the goal diffs
//! ([`goal_diff`]) and the current node ([`current_at`]).
//!
//! - [`build`]: nodes, goal lineage, orphans, completion (the definitions are in its
//!   documentation);
//! - [`diff`]: goal and hypothesis changes from the goals before a step to the goals after it;
//! - [`cursor`]: Lean's rule for the steps a cursor selects, and the side shown;
//! - `faults`: planted faults for the gates (crate-private; public with the feature
//!   `planted-faults` only).

pub mod build;
pub mod cursor;
pub mod diff;
pub(crate) mod faults;

pub use build::{build_dag, creator};
pub use cursor::{current_at, trailing_len};
pub use diff::{goal_diff, goal_diff_through, hyp_changes};
#[cfg(any(test, feature = "planted-faults"))]
pub use faults::{with_fault, AnalysisFault};
