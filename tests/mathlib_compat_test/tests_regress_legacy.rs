//! Regression tests for Mathlib4 declarations whose normalized text used to
//! lose a part of the statement.
//!
//! The passes in `normalize.rs` that take binders, bounds and operators
//! apart.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and names what has to be in the normalized
//! text, and what must not be.

#[allow(unused_imports)]
use super::corpus::{assert_normalizes, assert_parses};
