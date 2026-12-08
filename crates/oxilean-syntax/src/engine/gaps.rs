//! **Where the engine leaves Lean's behaviour, by name** (decisions (a) and (b) of
//! [`crate::engine`]).
//!
//! * [`not_implemented_fn`]: the function of a primitive or hand-written parser that phase 3a
//!   does not implement. It records [`EngineGap::NotImplemented`] with the constant's name in
//!   the state (kept for the whole run) and fails like an error so that control unwinds. It
//!   never panics and is never counted as a parse failure: callers look at
//!   [`ParserState::gap`] first.
//! * [`depth_guard_fn`]: the recursion guard of category parsers. Lean has no depth limit of its
//!   own (only its stack bounds it); the engine stops at [`ParserState::max_depth`] with
//!   [`EngineGap::DepthLimit`] instead of overflowing the Rust stack.
//! * [`category_parser_fn`]: `categoryParser catName prec` with Lean's shape
//!   (`adaptCacheableContextFn ({ · with prec }) (withCacheFn catName (categoryParserFn
//!   catName))`); `categoryParserFn` is [`super::category::category_parser_fn_impl`] (phase
//!   3b), behind the depth guard.

use super::category::category_parser_fn_impl;
use crate::name::Name;
use crate::parser::{
    adapt_cacheable_context_fn, with_cache_fn, CacheableParserContext, EngineGap, ParserContext,
    ParserFn, ParserState, Prec,
};
use std::sync::Arc;

/// The name of `categoryParser`.
pub const CATEGORY_PARSER: &str = "Lean.Parser.categoryParser";

/// The function of the native `name` that the engine does not implement: records the gap by
/// name and fails.
pub fn not_implemented_fn(name: Name) -> ParserFn {
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        s.mark_gap(EngineGap::NotImplemented(name.clone()));
    })
}

/// The body of the depth guard, one definition for the category guard ([`depth_guard_fn`]) and
/// the guard of hand-written recursion ([`crate::native::guard::native_depth_guard`]): with the
/// state `$s` (a `&mut ParserState` binding), at [`ParserState::max_depth`] records
/// [`EngineGap::DepthLimit`] and fails; otherwise runs `$run` one level deeper (counting
/// [`ParserState::deepest`] and, when asked, the address of a local of the guard's frame in
/// [`ParserState::depth_marks`]). A macro, not a function taking a closure, so that the category
/// guard's frame stays what `tests/engine_depth.rs` measured (a closure call added 674 bytes per
/// level in a debug build, 5,956 to 6,630, over the half-stack bound).
macro_rules! guarded_level {
    ($s:ident, $run:expr) => {{
        if $s.depth >= $s.max_depth {
            let depth = $s.depth;
            $s.mark_gap($crate::parser::EngineGap::DepthLimit(depth));
        } else {
            $s.depth += 1;
            $s.deepest = $s.deepest.max($s.depth);
            if let Some(marks) = $s.depth_marks.as_mut() {
                let here = 0u8;
                marks.push(($s.depth, std::ptr::addr_of!(here) as usize));
            }
            $run;
            $s.depth -= 1;
        }
    }};
}
pub(crate) use guarded_level;

/// Runs `p` one category level deeper; at [`ParserState::max_depth`] records
/// [`EngineGap::DepthLimit`] and fails instead.
pub fn depth_guard_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| guarded_level!(s, p(c, s)))
}

/// `categoryParserFn catName` (`categoryParserFnImpl`, phase 3b), behind the depth guard.
pub fn category_parser_fn_inner(cat_name: &Name) -> ParserFn {
    let cat_name = cat_name.clone();
    depth_guard_fn(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        category_parser_fn_impl(&cat_name, c, s)
    }))
}

/// `categoryParser catName prec`'s function: the precedence set, the parser cache under the
/// category's name, then [`category_parser_fn_inner`].
pub fn category_parser_fn(cat_name: Name, prec: Prec) -> ParserFn {
    adapt_cacheable_context_fn(
        move |c: &CacheableParserContext| CacheableParserContext { prec, ..c.clone() },
        with_cache_fn(cat_name.clone(), category_parser_fn_inner(&cat_name)),
    )
}
