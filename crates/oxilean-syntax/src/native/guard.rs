//! **The depth guard of hand-written recursion** (W10, decision N3.5 of the native design; step
//! S0b).
//!
//! Lean's tail-recursive `partial def`s are loops in this port; the recursion that nests with the
//! input is not (Verso's `blocksFn` → `blockFn` → `listItemFn` → `blocksFn`, Html's
//! `contentItemFn` → `element` → `contentWith`, …). Lean has no limit there (only its stack bounds
//! it); the engine stops with the named gap [`EngineGap::DepthLimit`] at
//! [`ParserState::max_depth`] instead of overflowing the Rust stack (decision (a) of
//! [`crate::engine`]). [`native_depth_guard`] is that guard for a native level: it shares the
//! counter of the category guard ([`crate::engine::gaps::depth_guard_fn`]), because the limit
//! protects one Rust stack and a native level and a category level both use it, and it records
//! [`ParserState::depth_marks`] the same way, so a family can measure the bytes one native level
//! uses (N3.5; `tests/engine_depth.rs` does it for category levels). The rule for a native
//! level (N3.5 as amended at the merge of the family `verso_quot`, 2026-12-08): 160 counted
//! levels of the deepest native recursion stay inside a 2 MiB stack in a debug build, with the
//! measured margin written in the family's test; a native level is not weighted and has no lower
//! limit of its own.
//!
//! Every recursive native function names this guard in its doc comment.
//!
//! Planted fault (gate G-DEPTH, unit): [`EngineFault::Native`]`{ family: "guard", fault:
//! "removed" }` runs the parser without counting the level.
//!
//! [`EngineFault::Native`]: crate::engine::faults::EngineFault::Native
//! [`EngineGap::DepthLimit`]: crate::parser::EngineGap::DepthLimit

use super::faults::{active, GUARD, REMOVED};
use crate::engine::gaps::guarded_level;
use crate::parser::{ParserContext, ParserState};

/// Runs `p` one native nesting level deeper, sharing the counter of the category depth guard
/// ([`crate::engine::gaps::depth_guard_fn`]): at [`ParserState::max_depth`] it records
/// [`crate::parser::EngineGap::DepthLimit`] and fails (`p` does not run). For hand-written
/// parsers whose Lean code recurses with the nesting of the input.
pub fn native_depth_guard(
    c: &ParserContext,
    s: &mut ParserState,
    p: impl FnOnce(&ParserContext, &mut ParserState),
) {
    if active(GUARD, REMOVED) {
        p(c, s);
        return;
    }
    guarded_level!(s, p(c, s));
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
