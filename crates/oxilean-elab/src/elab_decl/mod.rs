//! Auto-generated module structure

mod decl_blocks;
pub mod declelaberror_traits;
pub mod declpipeline_traits;
pub mod functions;
mod signatures;
pub mod types;
pub mod validationerror_traits;
pub mod validationwarning_traits;

// Re-export all types
pub use declelaberror_traits::*;
pub use declpipeline_traits::*;
pub use functions::*;
pub use types::*;
pub use validationerror_traits::*;
pub use validationwarning_traits::*;

#[cfg(test)]
mod decl_blocks_tests;
#[cfg(test)]
mod decl_forms_tests;
#[cfg(test)]
mod signatures_tests;
