//! Regression tests for Mathlib4 declarations that used to fail to parse.
//!
//! Pattern matching and block terms inside a statement (`match`, `fun |`,
//! `do`, `calc`).
//!
//! Each test holds real Mathlib4 declarations (shortened where the rest of
//! the statement is irrelevant) and checks that the normalized text parses
//! to the end of the input.

#[allow(unused_imports)]
use super::corpus::assert_parses;
