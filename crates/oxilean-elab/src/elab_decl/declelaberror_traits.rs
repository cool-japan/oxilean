//! # DeclElabError - Trait Implementations
//!
//! This module contains trait implementations for `DeclElabError`.
//!
//! ## Implemented Traits
//!
//! - `Display`
//! - `From`
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use crate::elaborate::{elaborate_expr, elaborate_with_expected_type, ElabError};
use std::fmt;

use super::types::DeclElabError;

impl fmt::Display for DeclElabError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeclElabError::User(u) => f.write_str(&u.message),
            DeclElabError::Limit(l) => f.write_str(&l.what),
            DeclElabError::Elab(e)
                if crate::tactic::trace::faults::active(
                    crate::tactic::trace::faults::TraceFault::DebugErrorText,
                ) =>
            {
                write!(f, "elaboration error: {:?}", e)
            }
            DeclElabError::Elab(e) => write!(f, "{}", e),
        }
    }
}

impl From<ElabError> for DeclElabError {
    fn from(e: ElabError) -> Self {
        DeclElabError::Elab(e)
    }
}
