//! The token function (`tokenFnAux`, `tokenFn`, `updateTokenCache`, `peekTokenAux`, `peekToken`,
//! `rawIdentFn`; `Lean/Parser/Basic.lean`) and the token cache (rule E1).
//!
//! # The token cache
//!
//! The state holds **one** cached token ([`crate::parser::TokenCacheEntry`]): the token last read
//! by [`token_fn`] with its start and stop positions. [`token_fn`] and [`peek_token`] reuse it
//! whenever they are asked for a token at its start position, **whatever the context**: the
//! forbidden tokens, the token table and the end of the input are not part of the key. This is
//! Lean's behaviour and it is reproduced on purpose (decision D6): with `syntax "@fz"
//! lookahead("do") termBeforeDo`, `@fz do 1` parses in Lean because `do` was read and cached
//! outside the forbidden region. A token function that fails does not update the cache.

use super::classes::{is_digit, is_id_first_or_begin_escape};
use super::faults::{active, Fault};
use super::ident::{ident_fn_aux, name_lit_aux};
use super::literal::{
    char_lit_fn_aux, is_raw_str_lit_start, number_fn_aux, raw_str_lit_fn_aux, str_lit_fn_aux,
};
use crate::engine::faults::{active as engine_fault, EngineFault};
use crate::name::Name;
use crate::parser::{ParserContext, ParserState, TokenCacheEntry};
use crate::syntax::{BytePos, Syntax};

/// The private `tokenFnAux`: one token at the current position, which is not the end of the
/// input. The first character decides (rule E1):
///
/// * `"`: a string literal;
/// * `'` not followed by another `'`: a character literal;
/// * a digit: a number;
/// * `` ` `` followed by an identifier-first character or `«`: a name literal;
/// * `r` followed by `#…#"`: a raw string literal;
/// * otherwise the longest token of the table at this position and an identifier, the identifier
///   winning only when it is strictly longer ([`super::ident::ident_fn_aux`]).
pub fn token_fn_aux(c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    let curr = c.input.get(i);
    if curr == '"' {
        s.set_pos(c.input.next(i));
        str_lit_fn_aux(i, true, c, s);
    } else if curr == '\'' && c.input.get_next(i) != '\'' {
        s.set_pos(c.input.next(i));
        char_lit_fn_aux(i, c, s);
    } else if is_digit(curr) {
        number_fn_aux(true, c, s);
    } else if curr == '`' && is_id_first_or_begin_escape(c.input.get_next(i)) {
        name_lit_aux(i, c, s);
    } else if curr == 'r' && is_raw_str_lit_start(c, c.input.next(i)) {
        s.set_pos(c.input.next(i));
        raw_str_lit_fn_aux(i, c, s);
    } else {
        let tk = c
            .tokens
            .match_prefix(c.input.input_string(), i, c.input.end_pos())
            .cloned();
        ident_fn_aux(i, tk.as_ref(), Name::anonymous(), true, c, s);
    }
}

/// The private `updateTokenCache startPos`: after a successful read of a token that started at
/// `start_pos`, the cache holds that token (the top of the stack) and the position after it.
/// Errors are not cached.
fn update_token_cache(start_pos: BytePos, s: &mut ParserState) {
    if s.has_error() {
        return;
    }
    let Some(token) = s.stx_stack.back() else {
        return;
    };
    s.cache.token_cache = TokenCacheEntry {
        start_pos,
        stop_pos: s.pos,
        token: token.clone(),
    };
}

/// Whether the token cache answers at `pos`: it holds a token that starts there (`tkc.startPos
/// == i`).
fn cache_hit(start: BytePos, stop: BytePos, pos: BytePos) -> bool {
    if active(Fault::NoTokenCache)
        || engine_fault(&EngineFault::NoTokenCache)
        || engine_fault(&EngineFault::NoCaches)
    {
        return false;
    }
    start == pos || (active(Fault::CacheRange) && start < pos && pos < stop)
}

/// `tokenFn expected`: the token at the current position, from the token cache if it holds a
/// token that starts here, otherwise read by [`token_fn_aux`] (and then cached). At the end of
/// the input: `unexpected end of input` with the given expected items.
pub fn token_fn(expected: &[String], c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    if c.input.at_end(i) {
        s.mk_eoi_error(expected.to_vec());
        return;
    }
    let tkc = &s.cache.token_cache;
    if cache_hit(tkc.start_pos, tkc.stop_pos, i) {
        let token = tkc.token.clone();
        let stop_pos = tkc.stop_pos;
        if active(Fault::CacheChecksForbidden)
            || engine_fault(&EngineFault::TokenCacheChecksForbidden)
        {
            if let Syntax::Atom(atom) = &token {
                if c.cacheable.forbidden_tks.iter().any(|f| **f == *atom.val) {
                    s.mk_error_at("forbidden token", i, None);
                    return;
                }
            }
        }
        s.push_syntax(token);
        s.set_pos(stop_pos);
    } else {
        token_fn_aux(c, s);
        update_token_cache(i, s);
    }
}

/// What [`peek_token`] leaves when the token cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeekError {
    /// The stack size before the attempt.
    pub ini_stack_sz: usize,
    /// The position before the attempt.
    pub ini_pos: BytePos,
}

impl PeekError {
    /// Lean's first component of the result: the state restored to before the attempt (the
    /// error cleared, the caches kept).
    pub fn restore(self, s: &mut ParserState) {
        s.restore(self.ini_stack_sz, self.ini_pos);
    }
}

/// `peekToken`: the token at the current position without consuming it.
///
/// * From the token cache when it holds a token that starts here (nothing else changes).
/// * Otherwise the token is read with [`token_fn`] and the state is restored to its position and
///   stack: the result is `Ok(token)` and the **token cache now holds the token** (Lean's
///   `restore` keeps the caches).
/// * If reading fails, Lean returns the restored state together with the failed state `s'`; its
///   one caller (`indexed`) continues with `s'`. Here `s` is left as that **failed** state and
///   the [`PeekError`] can restore it ([`PeekError::restore`]) when the restored state is wanted.
pub fn peek_token(c: &ParserContext, s: &mut ParserState) -> Result<Syntax, PeekError> {
    let tkc = &s.cache.token_cache;
    if cache_hit(tkc.start_pos, tkc.stop_pos, s.pos) {
        return Ok(tkc.token.clone());
    }
    let ini_stack_sz = s.stack_size();
    let ini_pos = s.pos;
    token_fn(&[], c, s);
    if s.has_error() {
        return Err(PeekError {
            ini_stack_sz,
            ini_pos,
        });
    }
    let stx = s.stx_stack.back().cloned().unwrap_or_default();
    s.restore(ini_stack_sz, ini_pos);
    Ok(stx)
}

/// `rawIdentFn includeWhitespace`: an identifier, ignoring the token table (a keyword is read as
/// an identifier). Not cached.
pub fn raw_ident_fn(include_whitespace: bool, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    if c.input.at_end(i) {
        s.mk_eoi_error(Vec::new());
    } else {
        ident_fn_aux(i, None, Name::anonymous(), include_whitespace, c, s);
    }
}
