//! # ElabError - Trait Implementations
//!
//! This module contains trait implementations for `ElabError`.
//!
//! ## Implemented Traits
//!
//! - `From`
//! - `Display`
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use super::types::ElabError;

/// A rejection by OxiLean's kernel inside the term elaborator is a limit of OxiLean, never the
/// user's error, and never printed in the kernel's words (decision D4, [`crate::verdict::kernel`]).
impl From<oxilean_kernel::KernelError> for ElabError {
    fn from(e: oxilean_kernel::KernelError) -> Self {
        ElabError::limit(
            crate::verdict::LimitKind::KernelRejected,
            format!(
                "OxiLean's kernel rejected a term the legacy elaborator built ({})",
                crate::verdict::kernel_reason(&e)
            ),
        )
    }
}

impl std::fmt::Display for ElabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text())
    }
}
