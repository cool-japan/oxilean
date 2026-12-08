//! Identifiers and the choice between an identifier and a token (`identFnAux`, `mkIdResult`,
//! `isToken`, `mkTokenAndFixPos`, `isIdCont`, `nameLitAux`; `Lean/Parser/Basic.lean`).
//!
//! An identifier is a sequence of parts separated by `.`: a part is `«…»` (any characters but
//! `»`) or an identifier-first character followed by identifier-rest characters; a `.` continues
//! the identifier only when an identifier-first character or `«` follows it. When the token table
//! has a token at the same position, the **token wins if it is at least as long** as the
//! identifier, both measured in UTF-8 bytes (rule E1).

use super::basic::{take_until_fn, take_while_fn, token_info};
use super::faults::{active, Fault};
use super::table::Token;
use super::trivia::whitespace;
use crate::name::{is_id_begin_escape, is_id_end_escape, is_id_first, is_id_rest, Name};
use crate::parser::{EmptyEnv, InputContext, ParserContext, ParserModuleContext, ParserState};
use crate::syntax::{kinds, BytePos, Syntax};
use std::sync::Arc;

/// `isIdCont`: whether the identifier continues at the current position: a `.` followed by an
/// identifier-first character or `«` (before the end of the input).
pub fn is_id_cont(c: &ParserContext, s: &ParserState) -> bool {
    let i = s.pos;
    if c.input.get(i) != '.' {
        return false;
    }
    let i = c.input.next(i);
    if c.input.at_end(i) {
        return false;
    }
    let curr = c.input.get(i);
    is_id_first(curr) || is_id_begin_escape(curr)
}

/// The private `isToken idStartPos idStopPos tk`: whether the token `tk` wins against the
/// identifier `id_start .. id_stop`: it is at least as long, in bytes.
fn is_token(id_start: BytePos, id_stop: BytePos, tk: Option<&Token>) -> bool {
    match tk {
        None => false,
        Some(tk) => {
            let id_len = id_start.byte_distance(id_stop);
            if active(Fault::IdentWinsTie) {
                return tk.len() > id_len;
            }
            tk.len() >= id_len
        }
    }
}

/// `mkTokenAndFixPos startPos tk`: pushes the token `tk` read at `start_pos` as an atom, with the
/// whitespace after it as trailing whitespace. Without a token: `token` expected at `start_pos`;
/// with a token of the context's forbidden tokens: `forbidden token` at `start_pos`.
pub fn mk_token_and_fix_pos(
    start_pos: BytePos,
    tk: Option<&Token>,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let Some(tk) = tk else {
        s.mk_error_at("token", start_pos, None);
        return;
    };
    if c.cacheable.forbidden_tks.iter().any(|f| f == tk) {
        s.mk_error_at("forbidden token", start_pos, None);
        return;
    }
    let stop_pos = start_pos.offset_by(tk.len());
    s.set_pos(stop_pos);
    whitespace(c, s);
    let info = token_info(c, start_pos, stop_pos, s.pos);
    s.push_syntax(Syntax::atom(info, tk));
}

/// `mkIdResult startPos tk val includeWhitespace`: the identifier `start_pos ..` current position
/// with the name `val`, unless the token `tk` wins ([`mk_token_and_fix_pos`]).
pub fn mk_id_result(
    start_pos: BytePos,
    tk: Option<&Token>,
    val: Name,
    include_whitespace: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let stop_pos = s.pos;
    if is_token(start_pos, stop_pos, tk) {
        mk_token_and_fix_pos(start_pos, tk, c, s);
        return;
    }
    let raw_val = c.input.substring_text(start_pos, stop_pos).to_owned();
    if include_whitespace {
        whitespace(c, s);
    }
    let info = token_info(c, start_pos, stop_pos, s.pos);
    s.push_syntax(Syntax::ident(info, &raw_val, val, Vec::new()));
}

/// `identFnAux startPos tk r includeWhitespace`: an identifier starting at the current position,
/// its name `r` extended by the parts read; `tk` is the longest token at `start_pos`. When no
/// identifier starts here, the token is taken ([`mk_token_and_fix_pos`]).
pub fn ident_fn_aux(
    start_pos: BytePos,
    tk: Option<&Token>,
    r: Name,
    include_whitespace: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let mut r = r;
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_eoi_error(Vec::new());
            return;
        }
        let curr = c.input.get(i);
        if is_id_begin_escape(curr) {
            let start_part = c.input.next(i);
            s.set_pos(start_part);
            take_until_fn(is_id_end_escape, c, s);
            if c.input.at_end(s.pos) {
                s.mk_unexpected_error_at("unterminated identifier escape", start_part);
                return;
            }
            let stop_part = s.pos;
            s.next(&c.input, stop_part);
            r = Name::mk_str(&r, c.input.extract(start_part, stop_part));
        } else if is_id_first(curr) {
            let start_part = i;
            s.next(&c.input, i);
            take_while_fn(is_id_rest, c, s);
            let stop_part = s.pos;
            r = Name::mk_str(&r, c.input.extract(start_part, stop_part));
        } else {
            mk_token_and_fix_pos(start_pos, tk, c, s);
            return;
        }
        if is_id_cont(c, s) {
            let dot = s.pos;
            s.next(&c.input, dot);
        } else {
            mk_id_result(start_pos, tk, r, include_whitespace, c, s);
            return;
        }
    }
}

/// The name of `text` when Lean's identifier reader reads the whole text as **one identifier**:
/// [`ident_fn_aux`] (`identFnAux` with no token at the start, an empty token table, no trailing
/// whitespace) run on `text`, without error, ending at the end of the text, with an identifier
/// on the stack. `None` otherwise: no identifier starts the text, an escape is not terminated,
/// or something other than `.` and a further part follows a part (`isIdCont`).
///
/// Used where a text known to be the raw text of an identifier must be turned into its name
/// (the canonical text of [`crate::canon`]), so that the component grammar is ported once.
pub fn identifier_name(text: &str) -> Option<Name> {
    if text.is_empty() {
        return None;
    }
    let c = ParserContext::for_run(
        InputContext::new(text, "<identifier>"),
        ParserModuleContext::new(Arc::new(EmptyEnv)),
        super::TokenTable::new(),
    );
    let mut s = ParserState::new(text, BytePos::new(0));
    ident_fn_aux(BytePos::new(0), None, Name::anonymous(), false, &c, &mut s);
    if s.has_error() || s.pos != BytePos::new(text.len()) || s.stack_size() != 1 {
        return None;
    }
    let stx = s.stx_stack.back()?;
    stx.is_ident().then(|| stx.get_id().clone())
}

/// The private `nameLitAux startPos`: a name literal `` `a.b `` whose backquote is at
/// `start_pos`: an identifier read after the backquote, turned into `(name "`a.b")`.
pub fn name_lit_aux(start_pos: BytePos, c: &ParserContext, s: &mut ParserState) {
    s.next(&c.input, start_pos);
    ident_fn_aux(start_pos, None, Name::anonymous(), true, c, s);
    if s.has_error() {
        return;
    }
    let lit = match s.stx_stack.back() {
        Some(Syntax::Ident(ident)) => Some(Syntax::mk_lit(
            kinds::name_lit().clone(),
            &ident.raw_val,
            ident.info,
        )),
        _ => None,
    };
    match lit {
        Some(lit) => {
            s.pop_syntax();
            s.push_syntax(lit);
        }
        None => s.mk_error("invalid Name literal"),
    }
}
