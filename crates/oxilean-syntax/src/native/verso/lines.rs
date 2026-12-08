//! **Paragraph continuation, argument values and line skipping of the Verso parser**
//! (`Lean/DocString/Parser.lean:746-836`; W10 step V1b of track T-verso): `lineContinues`,
//! `blockTailWs`, `valFn` (with its `onOneLine`), `skipChFn`, `skipToNewline`,
//! `skipRestOfLine`, `skipBlock` (with its `nonEmptyLine`), each the port of the Lean function
//! it names (`withCurrentStackSize` is with the position helpers, [`super::position`]).

use super::helpers::{atomic_fn_prime, expect_fn, line_tail_ws_fn, with_trailing, FAMILY};
use super::markers::block_opener_fn;
use crate::engine::choice::orelse_fn;
use crate::engine::repetition::many_fn;
use crate::engine::sequence::andthen_fn;
use crate::engine::tokens::eoi_fn;
use crate::name::{is_id_begin_escape, is_id_first, Name};
use crate::native::faults;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::token::basic::{ch_fn, satisfy_fn, take_until_fn, take_while_fn};
use crate::token::classes::is_whitespace;
use crate::token::literal::{number_fn_aux, str_lit_fn_aux};
use crate::token::raw_ident_fn;
use std::sync::Arc;

/// Planted fault: [`line_continues`] takes a blank line as a continuation.
pub const FAULT_BLANK_LINE_CONTINUES: &str = "blank-line-continues";
/// Planted fault: [`val_fn`] builds no `ArgVal.str` node over a failed string.
pub const FAULT_VAL_NO_NODE_ON_ERROR: &str = "val-no-node-on-error";
/// Planted fault: `skipBlock.nonEmptyLine` without its `atomicFn'`.
pub const FAULT_NON_EMPTY_LINE_NOT_ATOMIC: &str = "non-empty-line-not-atomic";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// `lineContinues c s` (`Parser.lean:751-764`): at a newline, whether the next line continues
/// a paragraph: after the newline and the spaces, `true` at the end of the input, `false` at a
/// second newline (a blank line), otherwise whether `blockOpenerFn` fails there (run on a copy
/// of the state: Lean's function is pure; a pending error makes it fail). `false` when the
/// current position is not a newline.
pub fn line_continues(c: &ParserContext, s: &ParserState) -> bool {
    let i = s.pos;
    if c.input.at_end(i) || c.input.get(i) != '\n' {
        return false;
    }
    let mut s = s.clone();
    s.next(&c.input, i);
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            return true;
        }
        let ch = c.input.get(i);
        if ch == ' ' {
            s.next(&c.input, i);
        } else if ch == '\n' {
            return fault(FAULT_BLANK_LINE_CONTINUES);
        } else {
            break;
        }
    }
    block_opener_fn()(c, &mut s);
    s.has_error()
}

/// `blockTailWs allowNewlines` (`Parser.lean:775-779`): nothing at the end of the input or away
/// from a newline; nothing when `allow_newlines` and [`line_continues`]; otherwise
/// `lineTailWsFn`.
pub fn block_tail_ws(allow_newlines: bool) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let i = s.pos;
        if c.input.at_end(i) || c.input.get(i) != '\n' {
            return;
        }
        if allow_newlines && line_continues(c, s) {
            return;
        }
        line_tail_ws_fn(c, s);
    })
}

/// The kind `` ``ArgVal.<name> `` (`Lean/DocString/Syntax.lean`).
fn arg_val_kind(name: &str) -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.ArgVal.{name}"))
}

/// `valFn.onOneLine startPos` (`Parser.lean:807-814`): the error `a string argument on one
/// line` (`mkUnexpectedTokenError` with the position after the literal) when the literal from
/// `start_pos` to the current position holds a newline.
fn on_one_line(start_pos: crate::syntax::BytePos, c: &ParserContext, s: &mut ParserState) {
    let mut i = start_pos;
    while i < s.pos {
        if c.input.get(i) == '\n' {
            let pos = s.pos;
            s.mk_unexpected_token_error("a string argument on one line", pos);
            return;
        }
        i = c.input.next(i);
    }
}

/// `valFn trailing` (`Parser.lean:785-805`): a string literal on one line, an identifier
/// (`rawIdentFn` without whitespace) or a numeral (`numberFnAux`), each under its node
/// `ArgVal.str` / `ArgVal.ident` / `ArgVal.num` (built over an error too), with `trailing` read
/// as the token's trailing whitespace when no error occurred; `unexpected end of input` at the
/// end, `identifier, string, or number` for any other character.
pub fn val_fn(trailing: ParserFn) -> ParserFn {
    let with_trailing = with_trailing(trailing);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let pos = s.pos;
        if c.input.at_end(pos) {
            s.mk_eoi_error(Vec::new());
            return;
        }
        let ch = c.input.get(pos);
        let i = s.stack_size();
        let finish = |s: &mut ParserState| {
            if !s.has_error() {
                with_trailing(c, s);
            }
        };
        if ch == '"' {
            let start_pos = s.pos;
            s.next(&c.input, start_pos);
            str_lit_fn_aux(start_pos, false, c, s);
            if !s.has_error() {
                on_one_line(start_pos, c, s);
            }
            finish(s);
            if s.has_error() && fault(FAULT_VAL_NO_NODE_ON_ERROR) {
                return;
            }
            s.mk_node(arg_val_kind("str"), i);
        } else if is_id_first(ch) || is_id_begin_escape(ch) {
            raw_ident_fn(false, c, s);
            finish(s);
            s.mk_node(arg_val_kind("ident"), i);
        } else if ch.is_ascii_digit() {
            number_fn_aux(false, c, s);
            finish(s);
            s.mk_node(arg_val_kind("num"), i);
        } else {
            s.mk_error("identifier, string, or number");
        }
    })
}

/// `skipChFn c` (`Parser.lean:820-821`): `expectFn (· == c) s!"'{c}'"`, nothing pushed.
pub fn skip_ch_fn(ch: char) -> ParserFn {
    expect_fn(move |d| d == ch, &format!("'{ch}'"))
}

/// `skipToNewline` (`Parser.lean:823-824`): `takeUntilFn (· == '\n')`.
pub fn skip_to_newline(c: &ParserContext, s: &mut ParserState) {
    take_until_fn(|ch| ch == '\n', c, s);
}

/// `skipRestOfLine` (`Parser.lean:826-827`): `skipToNewline >> (eoiFn <|> nl)`.
pub fn skip_rest_of_line() -> ParserFn {
    andthen_fn(
        Arc::new(skip_to_newline),
        orelse_fn(Arc::new(eoi_fn), Arc::new(super::markers::nl)),
    )
}

/// `skipBlock.nonEmptyLine` (`Parser.lean:832-836`): `atomicFn' (chFn '\n' >> takeWhileFn
/// (whitespace but no newline) >> satisfyFn (!·.isWhitespace) "non-whitespace" >>
/// skipToNewline)` (`Char.isWhitespace`: space, tab, CR, LF).
pub fn non_empty_line() -> ParserFn {
    let body = andthen_fn(
        ch_fn('\n', false),
        Arc::new(|c: &ParserContext, s: &mut ParserState| {
            take_while_fn(|ch| is_whitespace(ch) && ch != '\n', c, s);
            satisfy_fn(|ch| !is_whitespace(ch), "non-whitespace", c, s);
            if !s.has_error() {
                skip_to_newline(c, s);
            }
        }),
    );
    let atomic = atomic_fn_prime(body.clone());
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_NON_EMPTY_LINE_NOT_ATOMIC) {
            body(c, s)
        } else {
            atomic(c, s)
        }
    })
}

/// `skipBlock` (`Parser.lean:829-830`): `skipToNewline >> manyFn nonEmptyLine >> takeWhileFn
/// (· == '\n')`.
pub fn skip_block() -> ParserFn {
    let many = many_fn(non_empty_line());
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        skip_to_newline(c, s);
        if s.has_error() {
            return;
        }
        many(c, s);
        if s.has_error() {
            return;
        }
        take_while_fn(|ch| ch == '\n', c, s);
    })
}
