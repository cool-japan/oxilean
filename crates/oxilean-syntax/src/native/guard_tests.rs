//! Unit tests of [`super::native_depth_guard`] (step S0b; gate G-DEPTH, unit): a recursive
//! parser written here, nested `2 × DEFAULT_MAX_DEPTH` deep.

use super::native_depth_guard;
use crate::engine::faults::{with_fault, EngineFault};
use crate::native::faults::{GUARD, REMOVED};
use crate::parser::{
    EmptyEnv, EngineGap, InputContext, ParserContext, ParserModuleContext, ParserState,
    DEFAULT_MAX_DEPTH,
};
use crate::syntax::{BytePos, Syntax};
use crate::token::TokenTable;
use std::sync::Arc;

/// `parens := "(" >> parens? >> ")"`, written as a hand-written recursive parser: one native
/// level per `(`, through [`native_depth_guard`].
fn parens(c: &ParserContext, s: &mut ParserState) {
    if c.input.get(s.pos) != '(' || c.input.at_end(s.pos) {
        s.mk_error("'('");
        return;
    }
    let ini = s.stack_size();
    s.push_syntax(Syntax::mk_atom("("));
    s.set_pos(c.input.next(s.pos));
    if c.input.get(s.pos) == '(' && !c.input.at_end(s.pos) {
        native_depth_guard(c, s, parens);
        if s.has_error() {
            return;
        }
    }
    if c.input.get(s.pos) != ')' || c.input.at_end(s.pos) {
        s.mk_error("')'");
        return;
    }
    s.push_syntax(Syntax::mk_atom(")"));
    s.set_pos(c.input.next(s.pos));
    s.mk_node(crate::name::Name::mk_simple("parens"), ini);
}

/// Runs `parens` on `depth` nested pairs from a state at depth `start_depth`, on a thread with
/// `stack` bytes of stack; returns `(gap, deepest, depth after, error?)`.
fn run(depth: usize, start_depth: usize, stack: usize) -> (Option<EngineGap>, usize, usize, bool) {
    let fault_on = crate::native::faults::active(GUARD, REMOVED);
    let handle = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let body = move || {
                let input = format!("{}{}", "(".repeat(depth), ")".repeat(depth));
                let c = ParserContext::for_run(
                    InputContext::new(&input, "<parens>"),
                    ParserModuleContext::new(Arc::new(EmptyEnv)),
                    TokenTable::new(),
                );
                let mut s = ParserState::new(&input, BytePos::ZERO);
                s.depth = start_depth;
                s.deepest = start_depth;
                native_depth_guard(&c, &mut s, parens);
                (s.gap.clone(), s.deepest, s.depth, s.has_error())
            };
            if fault_on {
                with_fault(
                    EngineFault::Native {
                        family: GUARD,
                        fault: REMOVED,
                    },
                    body,
                )
            } else {
                body()
            }
        });
    match handle.map(|h| h.join()) {
        Ok(Ok(result)) => result,
        _ => panic!("the parsing thread did not finish"),
    }
}

const TWO_MIB: usize = 2 << 20;
const ONE_GIB: usize = 1 << 30;

#[test]
fn nesting_twice_the_limit_gives_the_named_gap_on_a_2_mib_stack() {
    let (gap, deepest, depth, error) = run(2 * DEFAULT_MAX_DEPTH, 0, TWO_MIB);
    assert_eq!(gap, Some(EngineGap::DepthLimit(DEFAULT_MAX_DEPTH)));
    assert_eq!(deepest, DEFAULT_MAX_DEPTH);
    assert_eq!(depth, 0, "every level unwound");
    assert!(error);
}

#[test]
fn under_the_limit_no_gap() {
    let (gap, deepest, depth, error) = run(DEFAULT_MAX_DEPTH, 0, TWO_MIB);
    assert_eq!(
        (gap, deepest, depth, error),
        (None, DEFAULT_MAX_DEPTH, 0, false)
    );
}

/// The counter is the category guard's: a native level entered at depth 159 is the 160th; the
/// next one meets the limit.
#[test]
fn the_counter_is_shared_with_the_category_guard() {
    let (gap, deepest, _, _) = run(1, DEFAULT_MAX_DEPTH - 1, TWO_MIB);
    assert_eq!((gap, deepest), (None, DEFAULT_MAX_DEPTH));
    let (gap, deepest, depth, _) = run(2, DEFAULT_MAX_DEPTH - 1, TWO_MIB);
    assert_eq!(gap, Some(EngineGap::DepthLimit(DEFAULT_MAX_DEPTH)));
    assert_eq!((deepest, depth), (DEFAULT_MAX_DEPTH, DEFAULT_MAX_DEPTH - 1));
}

/// Planted fault `guard`/`removed` (G-DEPTH, unit): on a large stack (1 GiB, as the corpus pass;
/// never on the small one, where a stack overflow would abort the test process) the run nested
/// `2 × DEFAULT_MAX_DEPTH` deep completes without the named gap, so the assertion of
/// [`nesting_twice_the_limit_gives_the_named_gap_on_a_2_mib_stack`] fails.
#[test]
fn planted_guard_removed_loses_the_named_gap() {
    let fault = EngineFault::Native {
        family: GUARD,
        fault: REMOVED,
    };
    let (gap, deepest, depth, error) = with_fault(fault, || run(2 * DEFAULT_MAX_DEPTH, 0, ONE_GIB));
    assert_ne!(
        gap,
        Some(EngineGap::DepthLimit(DEFAULT_MAX_DEPTH)),
        "fault not caught"
    );
    assert_eq!((gap, deepest, depth, error), (None, 0, 0, false));
}
