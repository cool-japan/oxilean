//! Character-level parser functions (`Lean/Parser/Basic.lean`: `satisfyFn`, `takeUntilFn`,
//! `takeWhileFn`, `takeWhile1Fn`, `hexDigitFn`, `rawFn`, `chFn`, `strAux`) and the small state
//! operations they are written with (`ParserState.next` is [`ParserState::next`]; `getNext`,
//! `extract` and `substring` are [`crate::parser::InputContext`]'s).
//!
//! The recursion of Lean's `partial def`s is written as loops here: a long comment or literal must
//! not grow the stack (the crate runs on WebAssembly with a small stack).
//!
//! **Unchecked reads.** Lean reads characters in two ways: `c.get' i h` after a test `¬ c.atEnd i`,
//! and `c.get i` without a test. The second reads the whole text, also past the end position of the
//! context, and gives `'A'` at or past the end of the text ([`crate::parser::InputContext::get`]).
//! The functions here keep each read as Lean has it, because the difference is observable: in
//! `'a` (end of input after the character) Lean reads `'A'` where it expects the closing quote
//! and reports the error one byte **past** the end of the input.

use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::{BytePos, SourceInfo, Span, Syntax};
use std::sync::Arc;

/// The source information of a token `start .. stop` whose trailing whitespace ends at
/// `trailing_stop`, as the token functions build it: `SourceInfo.original` with the empty leading
/// substring at `start` and the trailing substring `stop .. trailing_stop`, both made with
/// [`crate::parser::InputContext::substring`] (clipped to the end of the input).
pub fn token_info(
    c: &ParserContext,
    start: BytePos,
    stop: BytePos,
    trailing_stop: BytePos,
) -> SourceInfo {
    let leading =
        if crate::engine::faults::active(&crate::engine::faults::EngineFault::LeadingSpanOverToken)
        {
            c.input.substring(start, stop)
        } else {
            c.input.substring(start, start)
        };
    let mut trailing = c.input.substring(stop, trailing_stop);
    if crate::engine::faults::active(&crate::engine::faults::EngineFault::TrailingSpanShort)
        && !trailing.is_empty()
    {
        trailing.stop = BytePos::new(trailing.stop.byte_idx() - 1);
    }
    if super::faults::active(super::faults::Fault::TrailingAsLeading) {
        return SourceInfo::Original {
            leading: trailing,
            pos: start,
            trailing: Span::empty_at(stop),
            end_pos: stop,
        };
    }
    SourceInfo::Original {
        leading,
        pos: start,
        trailing,
        end_pos: stop,
    }
}

/// `satisfyFn p errorMsg`: one character that satisfies `p`. At the end of the input
/// `unexpected end of input`; otherwise `errorMsg` (Lean's default is `unexpected character`).
pub fn satisfy_fn(
    p: impl Fn(char) -> bool,
    error_msg: &str,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let i = s.pos;
    if c.input.at_end(i) {
        s.mk_eoi_error(Vec::new());
    } else if p(c.input.get(i)) {
        s.next(&c.input, i);
    } else {
        s.mk_unexpected_error(error_msg, Vec::new(), true);
    }
}

/// `takeUntilFn p`: skips characters until one satisfies `p` or the input ends. Never fails.
pub fn take_until_fn(p: impl Fn(char) -> bool, c: &ParserContext, s: &mut ParserState) {
    loop {
        let i = s.pos;
        if c.input.at_end(i) || p(c.input.get(i)) {
            return;
        }
        s.next(&c.input, i);
    }
}

/// `takeWhileFn p`: skips the characters that satisfy `p`. Never fails.
pub fn take_while_fn(p: impl Fn(char) -> bool, c: &ParserContext, s: &mut ParserState) {
    take_until_fn(|ch| !p(ch), c, s);
}

/// `takeWhile1Fn p errorMsg`: at least one character that satisfies `p`, then all that follow.
pub fn take_while1_fn(
    p: impl Fn(char) -> bool,
    error_msg: &str,
    c: &ParserContext,
    s: &mut ParserState,
) {
    satisfy_fn(&p, error_msg, c, s);
    if !s.has_error() {
        take_while_fn(p, c, s);
    }
}

/// `hexDigitFn`: one hexadecimal digit (`invalid hexadecimal numeral` otherwise).
pub fn hex_digit_fn(c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    if c.input.at_end(i) {
        s.mk_eoi_error(Vec::new());
        return;
    }
    let curr = c.input.get(i);
    let i = c.input.next(i);
    if curr.is_ascii_hexdigit() {
        s.set_pos(i);
    } else {
        s.mk_unexpected_error("invalid hexadecimal numeral", Vec::new(), true);
    }
}

/// The private `rawAux startPos trailingWs`: pushes the text from `start_pos` to the current
/// position as an atom; with `trailing_ws`, the whitespace after it is read as its trailing
/// whitespace.
fn raw_aux(start_pos: BytePos, trailing_ws: bool, c: &ParserContext, s: &mut ParserState) {
    let stop_pos = s.pos;
    let val = c.input.extract(start_pos, stop_pos).to_owned();
    let trailing_stop = if trailing_ws {
        super::trivia::whitespace(c, s);
        s.pos
    } else {
        stop_pos
    };
    let end_pos = start_pos.offset_by(val.len());
    let info = SourceInfo::Original {
        leading: c.input.substring(start_pos, start_pos),
        pos: start_pos,
        trailing: c.input.substring(stop_pos, trailing_stop),
        end_pos,
    };
    s.push_syntax(Syntax::atom(info, &val));
}

/// `rawFn p trailingWs`: runs `p` and pushes the text it consumed as one atom.
pub fn raw_fn(p: ParserFn, trailing_ws: bool) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let start_pos = s.pos;
        p(c, s);
        if !s.has_error() {
            raw_aux(start_pos, trailing_ws, c, s);
        }
    })
}

/// `chFn ch trailingWs`: the character `ch` as an atom (error `'ch'`).
pub fn ch_fn(ch: char, trailing_ws: bool) -> ParserFn {
    let msg = format!("'{ch}'");
    raw_fn(
        Arc::new(move |c: &ParserContext, s: &mut ParserState| satisfy_fn(|d| d == ch, &msg, c, s)),
        trailing_ws,
    )
}

/// `strAux sym errorMsg j`: the characters of `sym` from byte `j` on, one by one, without
/// tokenizing (`errorMsg` at the first character that differs or at the end of the input).
pub fn str_aux(sym: &str, error_msg: &str, j: usize, c: &ParserContext, s: &mut ParserState) {
    let Some(rest) = sym.get(j..) else {
        return;
    };
    for expected in rest.chars() {
        let i = s.pos;
        if c.input.at_end(i) || c.input.get(i) != expected {
            s.mk_error(error_msg);
            return;
        }
        s.next(&c.input, i);
    }
}
