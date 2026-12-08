//! **Nested runs of a parser from inside a hand-written parser** (W10, decision N3.2 of the
//! native design; step S0b).
//!
//! Two of the natives run a parser on a state of its own and copy back what Lean copies:
//!
//! * `scriptFnNoAntiquot` (`Mathlib/Util/Superscript.lean:142-143`) runs `p` on a **new input**
//!   (the un-superscripted text) with `ParserFn.run` (`Lean/Parser/Types.lean:575-579`) and
//!   `mkParserState` (`Lean/Parser/Extension.lean:547-548`): [`run_nested`];
//! * Verso's `earlyStopErrorFn` (`Lean/DocString/Parser.lean:2129`) reruns `blockFn` on the
//!   **same context** from a fresh state (`mkParserState c.inputString |>.setPos s.pos`):
//!   [`run_fresh_state`].
//!
//! Everything that is Lean's is Lean's: the inner context's cacheable part is the default of
//! `CacheableParserContext` (`Types.lean:180-186`: `prec 0`, `quotDepth 0`, no saved position, no
//! forbidden token, `suppressInsideQuot false`) for [`run_nested`] and the caller's for
//! [`run_fresh_state`]; the inner state is new (empty stack, `lhsPrec` 0, a fresh cache for the
//! input, no error, no recovered errors), so the inner cache and the inner recovered errors are
//! dropped with it, and the outer cache is never touched. The caller copies what Lean copies
//! (`scriptFnNoAntiquot`: the aligned position and the error, `:149`; `earlyStopErrorFn`: the
//! error and its position).
//!
//! The fields of [`ParserState`] that are **not** Lean's cross the boundary through one private
//! function (`transfer_in` / `transfer_out`), so the two helpers cannot drift:
//!
//! * in: `depth`, `max_depth`, `deepest`, `depth_marks` (moved), `gap` (moved), `lean_stderr`
//!   (moved). The inner run is on the same Rust stack as the outer one, so the depth counter goes
//!   on from the outer value (a fresh 0 would let a superscript nest [`ParserState::max_depth`]
//!   more category levels on top of the outer ones); a gap is sticky for the whole command
//!   (decision (b) of [`crate::engine`]), so a gap met before the call is kept.
//! * out: `depth` (back at its entry value), `deepest` (the maximum), `depth_marks`, `gap` (the
//!   first one of the whole run: a gap marked inside the inner run is the outer state's gap
//!   afterwards), `lean_stderr` (appended in order).
//!
//! Planted fault (gate G-CACHE-UNIT): [`EngineFault::Native`]`{ family: "nested", fault:
//! "shares-cache" }` hands the inner run the outer state's cache (and takes it back afterwards),
//! which answers inner positions with outer results (the unit case `nested-cache-collision`) and
//! stores inner entries into the outer cache.
//!
//! [`EngineFault::Native`]: crate::engine::faults::EngineFault::Native

use super::faults::{active, NESTED, SHARES_CACHE};
use crate::parser::{InputContext, ParserContext, ParserFn, ParserState};
use crate::syntax::BytePos;

/// `ParserFn.run p ictx c.toParserModuleContext c.tokens (mkParserState input)`
/// (`Lean/Parser/Types.lean:575-579`, `Lean/Parser/Extension.lean:547-548`) called from inside a
/// parser function of the outer run: runs `p` on `input` in a fresh context (the outer module
/// context and token table, the default cacheable part) and a fresh state at position 0, and
/// returns the inner state. The non-Lean fields of the state cross as the
/// [module documentation](self) says.
///
/// `input` is what `mkInputContext newStr fileName` gives (the caller builds it with
/// [`InputContext::mk_input_context`], which normalises `\r\n` to `\n` as Lean's does,
/// `Extension.lean:527-545`; an isolated `\r` stays, and the inner whitespace reader reports it
/// as real Lean does: the script case `sc-map-image-cr`). The inner state is made from the
/// context's text; [`run_nested_on`] takes the text of Lean's `mkParserState newStr` apart.
pub fn run_nested(
    p: &ParserFn,
    input: InputContext,
    c: &ParserContext,
    outer: &mut ParserState,
) -> ParserState {
    let text = input.input_string().to_owned();
    run_nested_on(p, input, &text, c, outer)
}

/// [`run_nested`] with the inner state made from `state_text`, Lean's `mkParserState newStr`
/// (`Superscript.lean:143`: the state of the **raw** `newStr`, while the input context holds the
/// normalised text; the two differ only when `newStr` has a `\r\n`). The state's text sizes only
/// the cache's sentinel, which lies past every inner position (the merge of the family
/// `script`, its shared edit request: Lean's arguments exactly).
pub fn run_nested_on(
    p: &ParserFn,
    input: InputContext,
    state_text: &str,
    c: &ParserContext,
    outer: &mut ParserState,
) -> ParserState {
    let inner_c = ParserContext::for_run(input, c.module.clone(), c.tokens.clone());
    let inner = ParserState::new(state_text, BytePos::ZERO);
    run_with(p, &inner_c, inner, outer)
}

/// `p c (mkParserState c.inputString |>.setPos pos)` (`Lean/DocString/Parser.lean:2129`, the
/// rerun of `earlyStopErrorFn`; `mkParserState`, `Lean/Parser/Extension.lean:547-548`): runs `p`
/// on the outer context `c` with a new state at `pos` (empty stack, `lhsPrec` 0, a fresh cache for
/// `c`'s input, no error, no recovered errors) and returns it. The non-Lean fields cross exactly
/// as in [`run_nested`], so a gap reached in the rerun (an unported part, a `DepthLimit`) survives
/// to the outer state and the depth counter goes on from the outer value.
pub fn run_fresh_state(
    p: &ParserFn,
    c: &ParserContext,
    pos: BytePos,
    outer: &mut ParserState,
) -> ParserState {
    let inner = ParserState::new(c.input.input_string(), pos);
    run_with(p, c, inner, outer)
}

/// The body both helpers share: the non-Lean fields in, the run, the non-Lean fields out.
fn run_with(
    p: &ParserFn,
    c: &ParserContext,
    mut inner: ParserState,
    outer: &mut ParserState,
) -> ParserState {
    transfer_in(outer, &mut inner);
    let shares_cache = active(NESTED, SHARES_CACHE);
    if shares_cache {
        std::mem::swap(&mut inner.cache, &mut outer.cache);
    }
    p(c, &mut inner);
    if shares_cache {
        std::mem::swap(&mut inner.cache, &mut outer.cache);
    }
    transfer_out(&mut inner, outer);
    inner
}

/// The non-Lean fields of the outer state handed to the inner one (decision N3.2).
fn transfer_in(outer: &mut ParserState, inner: &mut ParserState) {
    inner.depth = outer.depth;
    inner.max_depth = outer.max_depth;
    inner.deepest = outer.deepest;
    inner.depth_marks = outer.depth_marks.take();
    inner.gap = outer.gap.take();
    inner.lean_stderr = std::mem::take(&mut outer.lean_stderr);
}

/// The non-Lean fields of the inner state given back to the outer one (decision N3.2). The
/// inner run's guards unwind, so its depth is back at the outer value (a guard that does not
/// unwind is a bug of the inner parser, N3.7).
fn transfer_out(inner: &mut ParserState, outer: &mut ParserState) {
    debug_assert_eq!(
        inner.depth, outer.depth,
        "a depth guard of the nested run did not unwind"
    );
    outer.deepest = outer.deepest.max(inner.deepest);
    outer.depth_marks = inner.depth_marks.take();
    outer.gap = inner.gap.take();
    outer.lean_stderr = std::mem::take(&mut inner.lean_stderr);
}

#[cfg(test)]
#[path = "nested_tests.rs"]
mod tests;
