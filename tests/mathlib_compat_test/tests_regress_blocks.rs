//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Declarations that keep their body: `structure`, `class`, `inductive`,
//! `alias`.
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the declaration is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;
