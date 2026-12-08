//! **`withFn` and `adaptCacheableContext`** (phase 3d; `Lean/Parser/Types.lean:524-530`): the
//! combinators that map a parser's function and keep its information, and the function values
//! they take.
//!
//! `withFn f p = { p with fn := f p.fn }`; `adaptCacheableContext f = withFn
//! (adaptCacheableContextFn f)`. In the grammar data the argument `f` is a `native` leaf
//! (function-valued data): a constant, by its name, or a lambda of the record, `<record>#<k>`.
//! The engine has a function for the constants of [`crate::grammar::PARSER_FN_MAPS`] (the
//! toolchain constants of type `ParserFn → ParserFn` whose port it has; the list of all of them
//! is real Lean's, `tests/fixtures/engine/fn_types.out`). The other constants of that list (the
//! Verso helpers of `Lean.Doc.Parser`, `interpolatedStrFn`, Lake's TOML parser functions) are
//! declared by their families in the registry ([`crate::native::registry::FnMapDef`], W10
//! decision N2.3): [`parser_fn_map`] asks the registry after the engine's own ports, and `withFn
//! f p` with a registry map that has no port yet compiles, keeps `p`'s information, and its
//! function records the named gap `f` (the not-implemented outcome of a command that reaches
//! it). A lambda of a record (`<record>#<k>`, code the dump does not
//! carry) is not a function the engine can have: by the W9 gatekeeper's decision (fix GK-11)
//! `withFn <lambda> p` and `adaptCacheableContext <lambda> p` compile, keep `p`'s information,
//! and their function is the named gap of the lambda's id (`super::algebra::native_fn`, the same
//! rule for a lambda given to any native as a predicate or a map; no record of the dumps has
//! one). A constant id in none of the tables is still
//! [`crate::grammar::CompileError::UnknownNative`]. The toolchain has
//! **no** constant of type
//! `CacheableParserContext → CacheableParserContext` (same fixture): `adaptCacheableContext`
//! in data can only carry a lambda; the engine's combinator is [`adapt_cacheable_context`],
//! which Rust code (the oracle harness, the study's class-D lines) builds from a closure, as
//! Lean's six uses inside the primitives of `Basic.lean` do (`addQuotDepth`,
//! `suppressInsideQuot`, `withoutPosition`, `withForbidden`, `withForbiddens`,
//! `withoutForbidden`, each ported as its own primitive in [`super::context`]).
//!
//! The ids no grammar of the corpus uses (0 records of the dumps carry `withFn` or
//! `adaptCacheableContext`); the gate is the oracles of real Lean (`tests/engine_oracle.rs`,
//! `withfn-*`, `acc-*`).

use super::choice::{atomic_fn, lookahead_fn};
use super::faults::{active, EngineFault};
use super::gaps::not_implemented_fn;
use super::repetition::{many1_fn, many_aux, many_fn, optional_fn};
use super::scopes::{
    with_open_decl_fn, with_open_fn, with_set_option_fn, with_set_option_value_fn,
};
use crate::grammar::{CompileError, Value};
use crate::name::Name;
use crate::native::registry;
use crate::parser::{
    adapt_cacheable_context_fn, with_reset_cache_fn, CacheableParserContext, Parser, ParserContext,
    ParserFn, ParserState,
};
use std::sync::Arc;

/// A port of a Lean function of type `ParserFn → ParserFn`.
pub type ParserFnMap = fn(ParserFn) -> ParserFn;

/// `manyAux p` as a function value (its port takes the parser by reference).
fn many_aux_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| many_aux(&p, c, s))
}

/// The ports of the toolchain constants of type `ParserFn → ParserFn`, by Lean name (equal to
/// the ids of [`crate::grammar::PARSER_FN_MAPS`]; a unit test checks it). `manyAux._unsafe_rec`
/// is the compiler's implementation of the `partial def manyAux`, the same function.
pub const FN_MAP_IDS: &[&str] = &[
    "Lean.Parser.atomicFn",
    "Lean.Parser.lookaheadFn",
    "Lean.Parser.many1Fn",
    "Lean.Parser.manyAux",
    "Lean.Parser.manyAux._unsafe_rec",
    "Lean.Parser.manyFn",
    "Lean.Parser.optionalFn",
    "Lean.Parser.withOpenDeclFn",
    "Lean.Parser.withOpenFn",
    "Lean.Parser.withResetCacheFn",
    "Lean.Parser.withSetOptionFn",
    "Lean.Parser.withSetOptionValueFn",
];

/// The port of the constant `id` of type `ParserFn → ParserFn`, if the crate has it: one of the
/// engine's ([`FN_MAP_IDS`]), else the port of a registry family
/// ([`registry::fn_map_def`] with a `func`; decision N2.3).
pub fn parser_fn_map(id: &str) -> Option<ParserFnMap> {
    let f: ParserFnMap = match id {
        "Lean.Parser.atomicFn" => atomic_fn,
        "Lean.Parser.lookaheadFn" => lookahead_fn,
        "Lean.Parser.many1Fn" => many1_fn,
        "Lean.Parser.manyAux" | "Lean.Parser.manyAux._unsafe_rec" => many_aux_fn,
        "Lean.Parser.manyFn" => many_fn,
        "Lean.Parser.optionalFn" => optional_fn,
        "Lean.Parser.withOpenDeclFn" => with_open_decl_fn,
        "Lean.Parser.withOpenFn" => with_open_fn,
        "Lean.Parser.withResetCacheFn" => with_reset_cache_fn,
        "Lean.Parser.withSetOptionFn" => with_set_option_fn,
        "Lean.Parser.withSetOptionValueFn" => with_set_option_value_fn,
        _ => return registry::fn_map_def(id).and_then(|def| def.func),
    };
    Some(f)
}

/// `withFn f`'s function over `p`'s: `f p.fn`. Under the planted fault
/// [`EngineFault::WithFnDropsResult`], `p.fn` unchanged.
pub fn with_fn_fn(f: impl Fn(ParserFn) -> ParserFn, p: ParserFn) -> ParserFn {
    let mapped = f(p.clone());
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if active(&EngineFault::WithFnDropsResult) {
            p(c, s);
        } else {
            mapped(c, s);
        }
    })
}

/// `withFn f p` (`Lean/Parser/Types.lean:524`): `p` with its function mapped by `f`, its
/// information kept.
pub fn with_fn(f: impl Fn(ParserFn) -> ParserFn, p: Parser) -> Parser {
    let func = with_fn_fn(f, p.func.clone());
    Parser::new(p.info, func)
}

/// `adaptCacheableContext f p` (`Lean/Parser/Types.lean:529`): `withFn
/// (adaptCacheableContextFn f) p`, the run of `p` in a context whose cacheable part is mapped by
/// `f`.
pub fn adapt_cacheable_context(
    f: impl Fn(&CacheableParserContext) -> CacheableParserContext + Send + Sync + 'static,
    p: Parser,
) -> Parser {
    let f = Arc::new(f);
    with_fn(
        move |g| {
            let f = f.clone();
            adapt_cacheable_context_fn(move |c: &CacheableParserContext| f(c), g)
        },
        p,
    )
}

/// The id of a function value (`native` leaf): a constant's name or `<record>#<k>`.
fn function_id(value: &Value<Parser>) -> Result<&str, CompileError> {
    match value {
        Value::NativeFn(id) | Value::NativeClosure(id, _) => Ok(id),
        other => Err(CompileError::TypeMismatch {
            expected: "function",
            found: other.kind_name(),
        }),
    }
}

/// The function of the native `withFn f p` with `f` a function value of the grammar: the port of
/// the constant `f` names ([`parser_fn_map`]); for a toolchain constant of the type that a
/// registry family declares without a port yet ([`registry::fn_map_def`] with no `func`) the
/// named gap `f` ([`not_implemented_fn`]: `f p.fn` is Lean code the crate does not have); any
/// other id is
/// [`CompileError::UnknownNative`] (a lambda of a record never reaches this function:
/// `super::algebra::native_fn` makes it the lambda's named gap first).
pub fn with_fn_native(f: &Value<Parser>, p: ParserFn) -> Result<ParserFn, CompileError> {
    let id = function_id(f)?;
    if let Some(map) = parser_fn_map(id) {
        return Ok(with_fn_fn(map, p));
    }
    if registry::fn_map_def(id).is_some() {
        let gap = not_implemented_fn(Name::from_display(id).unwrap_or_else(|_| Name::dotted(id)));
        return Ok(with_fn_fn(move |_| gap.clone(), p));
    }
    Err(CompileError::UnknownNative(id.to_owned()))
}

/// The function of the native `adaptCacheableContext f p` with `f` a function value of the
/// grammar. No constant of the type `CacheableParserContext → CacheableParserContext` exists in
/// the toolchain, so there is no port to find: every constant id is
/// [`CompileError::UnknownNative`] (a lambda of a record is its named gap, made by
/// `super::algebra::native_fn` before this function is asked).
pub fn adapt_cacheable_context_native(
    f: &Value<Parser>,
    _p: ParserFn,
) -> Result<ParserFn, CompileError> {
    let id = function_id(f)?;
    Err(CompileError::UnknownNative(id.to_owned()))
}
