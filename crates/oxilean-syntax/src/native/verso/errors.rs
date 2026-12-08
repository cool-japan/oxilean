//! **The errors of unterminated constructs** (`Lean/DocString/Parser.lean:463-555`; W10 step
//! V1b of track T-verso): `atomAt`, `unterminatedError`, `unterminatedAtEnd`, `findCharSeqEnd`,
//! `longerBackticks?`, `unclosedCodeError`, `unterminatedDelimiterAtEnd`, each the port of the
//! Lean function it names. `findCharSeqEnd` (a tail-recursive `partial def`) is a loop.

use super::helpers::FAMILY;
use crate::native::faults;
use crate::native::registry::NatArg;
use crate::parser::{InputContext, ParserContext, ParserError, ParserFn, ParserState};
use crate::syntax::{BytePos, SourceInfo, Span, Syntax};
use std::sync::Arc;

/// Planted fault: [`unterminated_at_end`] pushes no `missing`.
pub const FAULT_UNTERMINATED_NO_MISSING: &str = "unterminated-no-missing";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// `atomAt c startPos stopPos` (`Parser.lean:467-470`): an atom of the text between the two
/// positions (`c.extract`, which reads beyond a moved end of the input), at that range, with
/// empty leading and trailing substrings (`mkEmptySubstringAt`, not clipped).
pub fn atom_at(c: &ParserContext, start_pos: BytePos, stop_pos: BytePos) -> Syntax {
    Syntax::atom(
        SourceInfo::Original {
            leading: Span::empty_at(start_pos),
            pos: start_pos,
            trailing: Span::empty_at(stop_pos),
            end_pos: stop_pos,
        },
        c.input.extract(start_pos, stop_pos),
    )
}

/// `unterminatedError c openPos openStop what nameOpenerLine` (`Parser.lean:478-485`): the
/// error `unterminated {what}` (with ` opened on line {line}` of the opener when
/// `name_opener_line`), expecting the opener's text again.
pub fn unterminated_error(
    c: &ParserContext,
    open_pos: BytePos,
    open_stop: BytePos,
    what: &str,
    name_opener_line: bool,
) -> ParserError {
    let opener = atom_at(c, open_pos, open_stop);
    let what = if name_opener_line {
        format!(
            "{what} opened on line {}",
            c.input.file_map().to_position(open_pos).line
        )
    } else {
        what.to_owned()
    };
    let text = c.input.extract(open_pos, open_stop).to_owned();
    ParserError {
        unexpected_tk: opener,
        unexpected: format!("unterminated {what}"),
        expected: vec![format!("'{text}'")],
    }
}

/// `unterminatedAtEnd openPos openStop what nameOpenerLine` (`Parser.lean:491-495`): at the end
/// of the input the error of [`unterminated_error`] (replacing any error) and a `missing`;
/// elsewhere nothing.
pub fn unterminated_at_end(
    open_pos: BytePos,
    open_stop: BytePos,
    what: &str,
    name_opener_line: bool,
) -> ParserFn {
    let what = what.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if c.input.at_end(s.pos) {
            s.set_error(unterminated_error(
                c,
                open_pos,
                open_stop,
                &what,
                name_opener_line,
            ));
            if !fault(FAULT_UNTERMINATED_NO_MISSING) {
                s.push_syntax(Syntax::Missing);
            }
        }
    })
}

/// `findCharSeqEnd ictx ch pos` (`Parser.lean:498-500`; a loop for Lean's tail call): the end
/// of the run of `ch` that begins at `pos`.
pub fn find_char_seq_end(ictx: &InputContext, ch: char, pos: BytePos) -> BytePos {
    let mut pos = pos;
    while !(ictx.at_end(pos) || ictx.get(pos) != ch) {
        pos = ictx.next(pos);
    }
    pos
}

/// `longerBackticks? c count start` (`Parser.lean:516-529`): on the rest of the opener's line
/// from `start`, the first run of at least `count` backticks, when it is longer than `count`
/// (`guard`); `None` for a run of exactly `count` and when there is no such run.
pub fn longer_backticks(
    c: &ParserContext,
    count: usize,
    start: BytePos,
) -> Option<(BytePos, BytePos)> {
    let mut i = start;
    while !c.input.at_end(i) && c.input.get(i) != '\n' {
        if c.input.get(i) == '`' {
            let seq_stop = find_char_seq_end(&c.input, '`', i);
            let n = i.byte_distance(seq_stop);
            if n >= count {
                return (n > count).then_some((i, seq_stop));
            }
            i = seq_stop;
        } else {
            i = c.input.next(i);
        }
    }
    None
}

/// `unclosedCodeError c openPos openStop count` (`Parser.lean:537-543`): `too many backticks:
/// expected {count} but got {n}` at a longer run on the opener's line ([`longer_backticks`]),
/// otherwise the unterminated inline code at the opener.
pub fn unclosed_code_error(
    c: &ParserContext,
    open_pos: BytePos,
    open_stop: BytePos,
    count: &NatArg,
) -> ParserError {
    match longer_backticks(c, count.word(), open_stop) {
        Some((seq_start, seq_stop)) => ParserError {
            unexpected_tk: atom_at(c, seq_start, seq_stop),
            unexpected: format!(
                "too many backticks: expected {count} but got {}",
                seq_start.byte_distance(seq_stop)
            ),
            expected: Vec::new(),
        },
        None => unterminated_error(c, open_pos, open_stop, "inline code", false),
    }
}

/// `unterminatedDelimiterAtEnd openPos delimiter what` (`Parser.lean:550-551`):
/// [`unterminated_at_end`] from `openPos` to `openPos + delimiter` (its UTF-8 size), naming the
/// opener's line.
pub fn unterminated_delimiter_at_end(open_pos: BytePos, delimiter: &str, what: &str) -> ParserFn {
    unterminated_at_end(open_pos, open_pos.offset_by(delimiter.len()), what, true)
}
