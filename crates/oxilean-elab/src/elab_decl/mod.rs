//! Auto-generated module structure

mod decl_blocks;
pub mod declelaberror_traits;
pub mod declpipeline_traits;
mod finish;
pub(crate) use finish::implicit_failed_error;
pub mod functions;
mod located;
mod not_elaborated;
pub use not_elaborated::structure_like_outcome;
mod signatures;
pub mod types;
pub mod validationerror_traits;
pub mod validationwarning_traits;

// Re-export all types
pub use declelaberror_traits::*;
pub use declpipeline_traits::*;
pub use finish::is_tactic_failure;
pub use functions::*;
pub use located::{
    elaborate_check_located, elaborate_decl_located, elaborate_decl_traced,
    elaborate_decl_traced_timed, LocatedDeclElabError,
};
pub use types::*;
pub use validationerror_traits::*;
pub use validationwarning_traits::*;

#[cfg(test)]
mod decl_blocks_tests;
#[cfg(test)]
mod decl_forms_tests;
#[cfg(test)]
mod signatures_tests;
