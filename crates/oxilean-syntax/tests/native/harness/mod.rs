//! **The native oracle harness** (wave W10, step S0c1; decision N5.2 of the native design): the
//! case files of a native family, the case language extended for natives, the generated Lean
//! program and the replay of real Lean's answers. Every family's replay test
//! (`tests/native_<family>.rs`) and `tests/native_harness.rs` (the harness's own tests and the
//! generator `native_program_writes`) include it.
//!
//! An including test target declares, at its root, the modules the harness builds on:
//!
//! ```text
//! mod common;
//! #[path = "engine/mod.rs"]
//! mod engine;
//! #[path = "grammar/mod.rs"]
//! mod grammar;
//! #[path = "native/harness/mod.rs"]
//! mod harness;
//! ```
//!
//! * [`cases`]: `cases.tsv` / `cases-port.tsv` (`id covers expr input start ctx pending`);
//! * [`expr`]: full constant names, wrapper defs, mangled private names (on top of the engine
//!   oracles' case language, `tests/engine/expr.rs`);
//! * [`lean`]: the program `cases.lean` (`T` line, `evalConst` of private names, `end=`,
//!   `opt:`, `open=`), and `program_is_current` ([`lean::check_current`]);
//! * [`menv`]: the environment of a `grammar=mathlib` case of a Mathlib family (its program's
//!   imports, Lean's module order from `OXILEAN_MODORDER_ROOT`);
//! * [`oracle`]: the replay against `cases.out` with the `T` line's token table, and the named
//!   skip of `grammar=mathlib` cases without `OXILEAN_GRAMMAR_ROOT`;
//! * [`authors`]: the author's `branches.tsv` (the label check) and `antiquots.tsv` (the
//!   antiquotation check against the registry's `AntiquotUse` constants);
//! * [`steps`]: one directory per author step (`<family>/<step>/`) and **the one entry point of
//!   a family's replay test**, [`steps::family_report`]; since S0c2 the Mathlib route
//!   ([`steps::answers_of`]: a toolchain family's answers beside its cases, a Mathlib family's
//!   under `OXILEAN_NATIVE_ORACLES/<family>/<step>/cases.out` or the named skip) and the
//!   regeneration of the stored answers with real Lean ([`steps::regenerate_family`]:
//!   `OXILEAN_LEAN_BIN` for a toolchain family, `OXILEAN_MATHLIB_LEAN` for a Mathlib family).
//!
//! The worked example of a family's replay test is `tests/native_comment.rs` (its module
//! documentation says what a family test must pin); its planted fault is
//! `tests/native_comment_faults.rs`. A function a case names that is no native and no constant
//! of the grammar data is declared as a helper of the registry
//! (`oxilean_syntax::native::registry::HelperDef`, see [`expr`]).
#![allow(dead_code)]

pub mod authors;
pub mod cases;
pub mod expr;
pub mod lean;
pub mod menv;
pub mod oracle;
pub mod steps;
