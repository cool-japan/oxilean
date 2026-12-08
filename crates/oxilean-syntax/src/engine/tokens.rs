//! **Token parsers as primitives** (`Lean/Parser/Basic.lean`): the functions the engine gives
//! the token primitives of the grammar (`symbolNoAntiquot`, `nonReservedSymbolNoAntiquot`,
//! `unicodeSymbolNoAntiquot`, `identNoAntiquot`, `rawIdentNoAntiquot`, `identEq`, the literal
//! parsers, `fieldIdx`, `rawCh`, `hygieneInfoNoAntiquot`, `checkNoImmediateColon`, `eoi`; rules
//! E0-E5, E18, E20).
//!
//! The token reader itself (`tokenFn` with its cache and the forbidden check, `satisfyFn`,
//! `takeWhile*`, `strAux`, `chFn`, `rawFn`, `pickNonNone`, the whitespace checks) is
//! [`crate::token`]; this module only adds what the primitives do on top of it.

use crate::name::Name;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::{kinds, SourceInfo, Span, Syntax};
use crate::token::basic::ch_fn;
use crate::token::leaves::{
    check_tail_no_ws, non_reserved_symbol_fn, symbol_fn, trim_ascii, unicode_symbol_fn,
};
use std::sync::Arc;

/// The function of `symbolNoAntiquot sym` (`symbolFn` of the trimmed symbol).
pub fn symbol_no_antiquot_fn(sym: &str) -> ParserFn {
    symbol_fn(trim_ascii(sym))
}

/// The function of `nonReservedSymbolNoAntiquot sym includeIdent` (`includeIdent` only changes
/// the information).
pub fn non_reserved_symbol_no_antiquot_fn(sym: &str) -> ParserFn {
    non_reserved_symbol_fn(trim_ascii(sym))
}

/// The function of `unicodeSymbolNoAntiquot sym asciiSym preserveForPP` (`preserveForPP` is
/// for the pretty printer only).
pub fn unicode_symbol_no_antiquot_fn(sym: &str, ascii_sym: &str) -> ParserFn {
    unicode_symbol_fn(trim_ascii(sym), trim_ascii(ascii_sym))
}

/// The function of `rawCh c trailingWs` (`chFn`).
pub fn raw_ch_fn(ch: char, trailing_ws: bool) -> ParserFn {
    ch_fn(ch, trailing_ws)
}

/// `hygieneInfoFn`: an empty identifier node `hygieneInfo` placed right after the previous token,
/// **taking over that token's trailing whitespace**; at the start (empty stack, or a top
/// without original information) an empty one at the current position.
pub fn hygiene_info_fn(_c: &ParserContext, s: &mut ParserState) {
    let finish = |pos, trailing: Span, s: &mut ParserState| {
        let info = SourceInfo::Original {
            leading: Span::empty_at(pos),
            pos,
            trailing,
            end_pos: pos,
        };
        let ident = Syntax::ident(info, "", Name::anonymous(), Vec::new());
        s.push_syntax(Syntax::mk_node(kinds::hygiene_info().clone(), vec![ident]));
    };
    if let Some(prev) = s.stx_stack.back().cloned() {
        if let SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        } = prev.get_tail_info()
        {
            let str = Span::empty_at(end_pos);
            s.pop_syntax();
            s.push_syntax(prev.set_tail_info(SourceInfo::Original {
                leading,
                pos,
                trailing: str,
                end_pos,
            }));
            finish(end_pos, trailing, s);
            return;
        }
    }
    let pos = s.pos;
    finish(pos, Span::empty_at(pos), s);
}

/// The function of `checkNoImmediateColon`: fails with "unexpected ':'" when the previous token
/// has no trailing whitespace and the next character is `:`.
pub fn check_no_immediate_colon_fn(c: &ParserContext, s: &mut ParserState) {
    let prev = s.stack_back();
    if !check_tail_no_ws(&prev) {
        return;
    }
    let i = s.pos;
    if c.input.at_end(i) {
        return;
    }
    if c.input.get(i) == ':' {
        s.mk_unexpected_error("unexpected ':'", Vec::new(), true);
    }
}

/// `eoiFn`: succeeds at the end of the input, fails with "expected end of file" (an expected
/// item, `missing` pushed) elsewhere.
pub fn eoi_fn(c: &ParserContext, s: &mut ParserState) {
    if !c.input.at_end(s.pos) {
        s.mk_error("expected end of file");
    }
}

/// The function of `identNoAntiquot` and friends, as [`ParserFn`]s.
pub fn leaf(f: fn(&ParserContext, &mut ParserState)) -> ParserFn {
    Arc::new(f)
}
