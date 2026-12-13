//! The parser type and everything a parser function touches: **the cut between the modules**.
//!
//! Lean's parser is a library of values of one type, `Parser`, each a pair of static information
//! and a function `ParserContext → ParserState → ParserState`. This module defines that type and
//! the types of its two arguments, and nothing that parses: the functions are written in
//! [`crate::token`], [`crate::engine`] and [`crate::native`].
//!
//! | Lean (`Lean/Parser/Types.lean`) | here |
//! |---|---|
//! | `Parser`, `TrailingParser`, `ParserFn` | [`Parser`], [`ParserFn`] |
//! | `ParserInfo`, `FirstTokens` | [`ParserInfo`], [`FirstTokens`] |
//! | `ParserState`, `ParserCache`, `SyntaxStack` | [`ParserState`], [`ParserCache`], [`crate::syntax::SyntaxStack`] |
//! | `Error` | [`ParserError`] |
//! | `InputContext`, `ParserModuleContext`, `CacheableParserContext`, `ParserContextCore`, `ParserContext` | the types of the same names |
//! | `PrattParsingTables`, `TokenMap`, `ParserCategory` | the types of the same names |
//! | the environment (`parserExtension`, namespaces, alias tables) | the view [`ParserEnv`] |
//!
//! # Rules fixed here
//!
//! * **One `Parser` type.** Every primitive, alias and native parser is built once, as one
//!   `Parser { info, func }`; there is no second representation of "a parser" in the engine
//!   (review-arch F3). Rules E26 (parser cache) and E27 (static information) of the engine study
//!   are implemented by the types and functions of this module.
//! * **The context is read-only for parser functions** and changes only through
//!   [`adapt_cacheable_context_fn`] and [`adapt_uncacheable_context_fn`]. Everything that
//!   changes *inside* a command is a field of the context: the token table, the environment
//!   view, the current namespace, the open declarations, the options, the quotation depth, the
//!   forbidden tokens, the saved position and the precedence.
//! * **The state is the only thing a parser function changes**: position, syntax stack, the
//!   pending error, recovered errors, `lhs_prec` and the caches.
//! * **Errors merge by one rule**, [`ParserState::merge_errors`] with [`ParserError::merge`].
//! * **The environment is read through [`ParserEnv`] only.**
//!
//! # The two caches, field by field (phase 3c, E-n)
//!
//! Compared with the pinned toolchain (`Lean/Parser/Types.lean`, `Lean/Parser/Basic.lean`,
//! v4.37.0-rc1); every field and step has its counterpart, none is missing or added.
//!
//! | Lean | here |
//! |---|---|
//! | `CacheableParserContext` (Types.lean:180-186): `prec`, `quotDepth`, `suppressInsideQuot`, `savedPos?`, `forbiddenTks : Array Token` | [`CacheableParserContext`] (`context.rs`): `prec`, `quot_depth`, `suppress_inside_quot`, `saved_pos`, `forbidden_tks` |
//! | its `BEq` (Types.lean:191-197): every field, the forbidden tokens by pointer first | its `PartialEq` (`context.rs`): the same, `Arc::ptr_eq` first |
//! | `ParserCacheKey extends CacheableParserContext` (Types.lean:257-260): the context, `parserName`, `pos`; `Hashable` by `(pos, parserName)` only (:262-264) | [`ParserCacheKey`] (`state.rs`): `context`, `parser_name`, `pos`; `Hash` by position and name |
//! | `ParserCacheEntry` (Types.lean:266-270): `stx`, `lhsPrec`, `newPos`, `errorMsg` | [`ParserCacheEntry`] (`state.rs`): `stx`, `lhs_prec`, `new_pos`, `error_msg` |
//! | `TokenCacheEntry` (Types.lean:252-255): `startPos`, `stopPos`, `token` | [`TokenCacheEntry`] (`state.rs`): `start_pos`, `stop_pos`, `token` |
//! | `ParserCache` (Types.lean:272-274), `initCacheForInput` (:276-278: token cache at `rawEndPos + ' '`) | [`ParserCache`], [`ParserCache::for_input`] (`state.rs`) |
//! | `withCacheFn` (Types.lean:560-570): hit pushes `stx`, sets `lhsPrec`, `pos`, `errorMsg`, keeps caches and recovered errors; miss runs `p` with the stack hidden (`withStackDrop`), `lhsPrec := 0`, `errorMsg := none`, stores the top (the `panic!` on stack growth is dropped by the compiler) | [`with_cache_fn`] |
//! | `withResetCacheFn` (Types.lean:541-544): empty parser cache, whole stack visible, the old cache back afterwards | [`with_reset_cache_fn`] |
//! | `adaptCacheableContextFn` (:526-527), `adaptUncacheableContextFn` (:550-551, through `withResetCacheFn`) | [`adapt_cacheable_context_fn`], [`adapt_uncacheable_context_fn`] |
//! | `tokenFn` (Basic.lean:1057-1067): a hit when `tkc.startPos == i`, **no forbidden-token check** on a hit; `updateTokenCache` (:1047-1055): only after a read without error and with a non-empty stack | `crate::token::token_fn`, `update_token_cache` (`token/reader.rs`) |
//!
//! Where Lean applies the parser cache: `categoryParser` (Basic.lean:1776, `withCacheFn catName`
//! under the precedence of the call; here [`crate::engine::gaps`]) and every builtin parser
//! written with `leading_parser` and no parameters (`elabParserMacroAux`,
//! `Lean/Elab/BuiltinNotation.lean:166-179`, wraps it in `withCache kind`; these come with the
//! grammar data, 815 `withCache` nodes in `data/core.jsonl`, compiled by the algebra). The cache
//! is emptied for the extent of `withResetCache` (`doIf`, `Lean/Parser/Do.lean:176`) and of every
//! `adaptUncacheableContextFn` (Extension.lean: `evalParserConst` :446, `evalInsideQuot` :461,
//! `withNamespaces` of `withOpen` :670, `withSetOptionValueFnCore` :735, `parserOfStack` :847;
//! `withoutVersoSyntax`, `Lean/DocString/Parser.lean:2304`; the `%%%` token of the Verso
//! parsers, `Lean/DocString/Parser.lean:1393` and `Syntax.lean:513`).

mod context;
mod env;
mod error;
mod info;
mod state;
mod tables;

#[cfg(test)]
mod tests;

pub use context::{
    CacheableParserContext, DataValue, InputContext, OpenDecl, Options, ParserContext,
    ParserContextCore, ParserModuleContext,
};
pub use env::{
    parse_time_open, parse_time_open_ids, resolve_namespace, EmptyEnv, EnvRef, ParserConst,
    ParserConstError, ParserConstType, ParserEnv, ParserResolution,
};
pub use error::ParserError;
pub use info::{CollectKinds, CollectTokens, FirstTokens, KindSet, ParserInfo};
pub use state::{
    keep_top, EngineGap, ParserCache, ParserCacheEntry, ParserCacheKey, ParserCacheMap,
    ParserState, RecoveredError, TokenCacheEntry, DEFAULT_MAX_DEPTH, STACK_BACK_PANIC,
};
pub use tables::{
    AliasEntry, AliasValue, BinaryAlias, LeadingIdentBehavior, ParserCategory, PrattParsingTables,
    TableEntry, TokenMap, UnaryAlias,
};

use crate::engine::faults::{active as engine_fault, EngineFault};
use crate::name::Name;
use crate::token::TokenTable;
use std::fmt;
use std::sync::Arc;

/// A precedence (`Nat` in Lean): the binding strength of a parser, 0 to [`MAX_PREC`].
pub type Prec = u32;

/// A priority (`Nat` in Lean): the rank of a parser among the alternatives of its category.
pub type Prio = u32;

/// `maxPrec` (`max`): function position, atoms.
pub const MAX_PREC: Prec = 1024;
/// `argPrec` (`arg`): application arguments.
pub const ARG_PREC: Prec = 1023;
/// `leadPrec` (`lead`): terms that are not meant to be arguments (`fun`, `let`, …).
pub const LEAD_PREC: Prec = 1022;
/// `minPrec` (`min`).
pub const MIN_PREC: Prec = 10;

/// `Lean.Parser.ParserFn`: a parser function. It reads the context, and changes the state in
/// place (Lean: `ParserContext → ParserState → ParserState`, with the state used linearly).
///
/// The conventions a parser function keeps are those of [`ParserState`]: on success push the
/// result; on failure set the error and leave at least one element for the enclosing node; never
/// touch the stack below the size found at entry.
pub type ParserFn = Arc<dyn Fn(&ParserContext, &mut ParserState) + Send + Sync>;

/// `Lean.Parser.Parser` (and `TrailingParser`, which is the same type): static information and
/// function.
///
/// A trailing parser is a parser that expects the left-hand side on top of the stack when it
/// starts; whether a parser is leading or trailing is recorded where it is registered
/// ([`ParserConst::leading`], the two tables of a category), not in the value.
#[derive(Clone)]
pub struct Parser {
    /// `info`: first tokens, mentioned tokens, kinds.
    pub info: ParserInfo,
    /// `fn`: the function.
    pub func: ParserFn,
}

impl Parser {
    /// A parser from its two parts.
    pub fn new(info: ParserInfo, func: ParserFn) -> Parser {
        Parser { info, func }
    }

    /// A parser from a function, with the default information (nothing collected, first tokens
    /// unknown): Lean's `{ fn := f }`.
    pub fn from_fn(
        func: impl Fn(&ParserContext, &mut ParserState) + Send + Sync + 'static,
    ) -> Parser {
        Parser {
            info: ParserInfo::default(),
            func: Arc::new(func),
        }
    }

    /// Calls the function (`p.fn c s`).
    pub fn run(&self, c: &ParserContext, s: &mut ParserState) {
        (self.func)(c, s);
    }

    /// `withFn f p`: the same information with the function mapped.
    pub fn with_fn(&self, f: impl FnOnce(ParserFn) -> ParserFn) -> Parser {
        Parser {
            info: self.info.clone(),
            func: f(self.func.clone()),
        }
    }
}

impl fmt::Debug for Parser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Parser")
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

/// `ParserFn.run p ictx pmctx tokens s`: runs a parser function from outside the parser, in a
/// fresh context ([`ParserContext::for_run`]) for the given input, environment snapshot and
/// token table.
pub fn run_parser_fn(
    p: &ParserFn,
    input: InputContext,
    module: ParserModuleContext,
    tokens: TokenTable,
    s: &mut ParserState,
) {
    p(&ParserContext::for_run(input, module, tokens), s);
}

/// `adaptCacheableContextFn f p`: runs `p` in a context whose **cacheable** part is mapped by
/// `f` (precedence, quotation depth, saved position, forbidden tokens). The parser cache stays
/// valid because this part is in its key.
pub fn adapt_cacheable_context_fn(
    f: impl Fn(&CacheableParserContext) -> CacheableParserContext + Send + Sync + 'static,
    p: ParserFn,
) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| p(&c.map_cacheable(&f), s))
}

/// Lean's private `withStackDrop drop p`: runs `p` with the first `drop` elements of the
/// underlying stack hidden and restores the previous setting.
fn with_stack_drop(drop: usize, p: &ParserFn, c: &ParserContext, s: &mut ParserState) {
    let init_drop = s.stx_stack.drop_count();
    s.stx_stack.set_drop(drop);
    p(c, s);
    s.stx_stack.set_drop(init_drop);
}

/// `withResetCacheFn p`: runs `p` with an empty parser cache and the whole stack accessible, and
/// puts the previous parser cache back afterwards. What `p` cached is dropped. The token cache
/// is **not** reset.
///
/// `Lean/Parser/Types.lean:541-544`. Under the planted fault
/// [`EngineFault::ParserCacheKeptAcrossReset`] `p` starts from a copy of the cache instead
/// (gate: the oracle case `q-cache-reset-token` of `tests/engine_quotations.rs`, recorded from
/// real Lean).
pub fn with_reset_cache_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let saved = std::mem::take(&mut s.cache.parser_cache);
        if engine_fault(&EngineFault::ParserCacheKeptAcrossReset) {
            s.cache.parser_cache = saved.clone();
        }
        with_stack_drop(0, &p, c, s);
        s.cache.parser_cache = saved;
    })
}

/// `adaptUncacheableContextFn f p`: runs `p` in a context mapped by `f` in **any** of its parts
/// (token table, environment view, namespace, open declarations, options, input). Because such
/// a change invalidates cached results, the parser cache is empty while `p` runs
/// ([`with_reset_cache_fn`]).
///
/// The token cache is keyed by the start position only and is not reset here: a caller that
/// changes the token table after a token was read at the current position has to deal with the
/// cached token, as in Lean.
pub fn adapt_uncacheable_context_fn(
    f: impl Fn(&ParserContextCore) -> ParserContextCore + Send + Sync + 'static,
    p: ParserFn,
) -> ParserFn {
    with_reset_cache_fn(Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(&c.map_core(&f), s)
    }))
}

/// `withCacheFn parserName p`: runs `p` through the parser cache (rule E26).
///
/// The key is the cacheable part of the context, `parser_name` and the position.
///
/// * **Hit**: the cached syntax is pushed and `lhs_prec`, position and error are set from the
///   entry. The caches and the recovered errors of the current state are kept: errors that the
///   cached run had recovered from are **not** reported again.
/// * **Miss**: `p` runs with `lhs_prec` 0, no error and **the whole stack hidden**, so that its
///   result cannot depend on what was parsed before; then its result is stored. `p` must push
///   exactly one syntax; if it does not, the top of the stack is stored anyway. Lean's source
///   has `panic!` there (`withCacheFn: unexpected stack growth …`), but the toolchain prints
///   nothing: the panic is a statement of type `Id Unit` whose value is unused, and the compiler
///   drops it (measured: oracle case `withcache-growth` of `tests/engine_oracle.rs`, whose
///   standard error has no such line). So nothing is recorded here either.
///
/// Consequently `p` must be a parser whose behaviour depends on nothing but the key: category
/// parsers and parsers wrapped by `withCache`.
pub fn with_cache_fn(parser_name: Name, p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let key = ParserCacheKey {
            context: cache_key_context(&c.cacheable),
            parser_name: parser_name.clone(),
            pos: s.pos,
        };
        let cache_off =
            engine_fault(&EngineFault::NoParserCache) || engine_fault(&EngineFault::NoCaches);
        if let Some(entry) = s.cache.parser_cache.get(&key).filter(|_| !cache_off) {
            let entry = entry.clone();
            s.stx_stack.push(entry.stx);
            s.lhs_prec = entry.lhs_prec;
            s.pos = entry.new_pos;
            s.error_msg = entry.error_msg;
            return;
        }
        let init_stack_sz = s.stx_stack.raw_size();
        s.lhs_prec = 0;
        s.error_msg = None;
        with_stack_drop(init_stack_sz, &p, c, s);
        let entry = ParserCacheEntry {
            stx: s.stx_stack.back().cloned().unwrap_or_default(),
            lhs_prec: s.lhs_prec,
            new_pos: s.pos,
            error_msg: s.error_msg.clone(),
        };
        if !cache_off {
            s.cache.parser_cache.insert(key, entry);
        }
    })
}

/// The context part of a parser-cache key: the whole cacheable context
/// (`c.toCacheableParserContext`, Types.lean:561), except under the planted faults of gate G-n
/// that drop the quotation depth, the forbidden tokens or the precedence from it.
fn cache_key_context(c: &CacheableParserContext) -> CacheableParserContext {
    if engine_fault(&EngineFault::ParserCacheKeyWithoutPrec) {
        return CacheableParserContext {
            prec: 0,
            ..c.clone()
        };
    }
    if engine_fault(&EngineFault::ParserCacheKeyWithoutQuotDepth) {
        return CacheableParserContext {
            quot_depth: 0,
            ..c.clone()
        };
    }
    if engine_fault(&EngineFault::ParserCacheKeyWithoutForbidden) {
        return CacheableParserContext {
            forbidden_tks: Arc::from(Vec::new()),
            ..c.clone()
        };
    }
    c.clone()
}
