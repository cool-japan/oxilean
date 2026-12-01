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
    ParserConstError, ParserEnv, ParserResolution,
};
pub use error::ParserError;
pub use info::{CollectKinds, CollectTokens, FirstTokens, KindSet, ParserInfo};
pub use state::{
    ParserCache, ParserCacheEntry, ParserCacheKey, ParserCacheMap, ParserState, RecoveredError,
    TokenCacheEntry,
};
pub use tables::{
    AliasEntry, AliasValue, BinaryAlias, LeadingIdentBehavior, ParserCategory, PrattParsingTables,
    TableEntry, TokenMap, UnaryAlias,
};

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
pub fn with_reset_cache_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let saved = std::mem::take(&mut s.cache.parser_cache);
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
///   exactly one syntax; if it does not, Lean prints a panic message and stores the top of the
///   stack anyway, and so does this port, without the message.
///
/// Consequently `p` must be a parser whose behaviour depends on nothing but the key: category
/// parsers and parsers wrapped by `withCache`.
pub fn with_cache_fn(parser_name: Name, p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let key = ParserCacheKey {
            context: c.cacheable.clone(),
            parser_name: parser_name.clone(),
            pos: s.pos,
        };
        if let Some(entry) = s.cache.parser_cache.get(&key) {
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
        s.cache.parser_cache.insert(key, entry);
    })
}
