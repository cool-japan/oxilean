//! **The list-marker lookaheads of the Verso parser** (`Lean/DocString/Parser.lean:1600-1651`;
//! W10 step V1c of track T-verso): `lookaheadOrderedListMarker` and
//! `lookaheadUnorderedListMarker`, each the port of the Lean function it names. Their parameter
//! `p` is a Lean function of the list type; here a Rust closure that builds the parser to run
//! (the callers are `orderedListFn` and `unorderedListFn` of step V4, `Parser.lean:1730-1740`).

use super::helpers::{ignore_fn, skip_fn, FAMILY};
use super::markers::{only_block_openers, OrderedListType, UnorderedListType};
use super::position::check_indent_ge;
use crate::engine::choice::orelse_fn;
use crate::engine::sequence::andthen_fn;
use crate::native::faults;
use crate::parser::{ParserContext, ParserError, ParserFn, ParserState};
use crate::syntax::Syntax;
use crate::token::basic::{ch_fn, take_while1_fn};
use std::sync::Arc;

/// Planted fault: [`lookahead_unordered_list_marker`] shrinks the stack when no space follows
/// the marker (Lean resets only the position there).
pub const FAULT_ULM_NO_SPACE_SHRINKS: &str = "ulm-no-space-shrinks";
/// Planted fault: [`lookahead_ordered_list_marker`] reports a bad character after the digits at
/// that character instead of at the start.
pub const FAULT_OLM_BAD_CHAR_AT_CHAR: &str = "olm-bad-char-at-char";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// The start number of an ordered list marker: Lean's `Int` of `digits.toNat?`, a natural number
/// of any size, kept as its decimal text without leading zeros (`"0"` for zero), so that no
/// marker fails for its size where Lean's unbounded `Nat` reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListStart(String);

impl ListStart {
    /// `String.toNat?` of a non-empty run of ASCII digits.
    fn of_digits(digits: &str) -> ListStart {
        let trimmed = digits.trim_start_matches('0');
        ListStart(if trimmed.is_empty() {
            "0".to_owned()
        } else {
            trimmed.to_owned()
        })
    }

    /// The decimal text of the number.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `(onlyBlockOpeners >> checkIndentGe "list marker")`, the first test of both lookaheads.
fn opener_check() -> ParserFn {
    andthen_fn(Arc::new(only_block_openers), check_indent_ge("list marker"))
}

/// `chFn ' ' <|> chFn '\n'`.
fn space_or_newline() -> ParserFn {
    orelse_fn(ch_fn(' ', false), ch_fn('\n', false))
}

/// `lookaheadOrderedListMarker p` (`Parser.lean:1600-1629`): after `onlyBlockOpeners >>
/// checkIndentGe "list marker"` (a failure resets the position and the stack), a run of ASCII
/// digits (`takeWhile1Fn`, its failure resets the position and shrinks the stack), then `.` or
/// `)` and a space or newline; every later failure resets only the position (the end of the
/// input is `mkEOIError`, another character `unexpected '{c}'` with `'.'`, `')'` expected and no
/// `missing`). On success `p type n` runs from the digits with the stack as it was.
pub fn lookahead_ordered_list_marker(
    p: impl Fn(OrderedListType, ListStart) -> ParserFn + Send + Sync + 'static,
) -> ParserFn {
    let check = opener_check();
    let digits_fn = ignore_fn(Arc::new(|c: &ParserContext, s: &mut ParserState| {
        take_while1_fn(|ch| ch.is_ascii_digit(), "digits", c, s)
    }));
    let after = space_or_newline();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        let ini_sz = s.stx_stack.size();
        check(c, s);
        if s.has_error() {
            s.set_pos(ini_pos);
            s.shrink_stack(ini_sz);
            return;
        }
        let num_pos = s.pos;
        digits_fn(c, s);
        if s.has_error() {
            s.pos = ini_pos;
            s.shrink_stack(ini_sz);
            return;
        }
        // `digits.toNat?` is `some` for every non-empty run of ASCII digits (Parser.lean:1611-1612).
        let n = ListStart::of_digits(c.input.extract(num_pos, s.pos));
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_eoi_error(Vec::new());
            s.pos = ini_pos;
            return;
        }
        let (next, ty): (ParserFn, OrderedListType) = match c.input.get(i) {
            '.' => {
                s.next(&c.input, i);
                (after.clone(), OrderedListType::NumDot)
            }
            ')' => {
                s.next(&c.input, i);
                (after.clone(), OrderedListType::ParenAfter)
            }
            other => {
                s.set_error(ParserError {
                    unexpected_tk: Syntax::Missing,
                    unexpected: format!("unexpected '{other}'"),
                    expected: vec!["'.'".to_owned(), "')'".to_owned()],
                });
                (Arc::new(skip_fn), OrderedListType::NumDot)
            }
        };
        if s.has_error() {
            if !fault(FAULT_OLM_BAD_CHAR_AT_CHAR) {
                s.pos = ini_pos;
            }
            return;
        }
        next(c, s);
        if s.has_error() {
            s.pos = ini_pos;
            return;
        }
        s.shrink_stack(ini_sz);
        s.set_pos(num_pos);
        p(ty, n)(c, s);
    })
}

/// `lookaheadUnorderedListMarker p` (`Parser.lean:1634-1651`): after `onlyBlockOpeners >>
/// checkIndentGe "list marker"` (a failure resets the position and the stack), at the end of the
/// input `mkEOIError` (position and stack reset); `*`, `-` or `+` (another character: `'{c}'`
/// with `*`, `-`, `+` expected and no `missing`, the position reset), then a space or newline
/// (its failure resets only the position). On success `p type` runs from the marker with the
/// stack as it was.
pub fn lookahead_unordered_list_marker(
    p: impl Fn(UnorderedListType) -> ParserFn + Send + Sync + 'static,
) -> ParserFn {
    let check = opener_check();
    let after = space_or_newline();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        let ini_sz = s.stx_stack.size();
        check(c, s);
        let marker_pos = s.pos;
        if s.has_error() {
            s.set_pos(ini_pos);
            s.shrink_stack(ini_sz);
            return;
        }
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_eoi_error(Vec::new());
            s.set_pos(ini_pos);
            s.shrink_stack(ini_sz);
            return;
        }
        let ty = match c.input.get(i) {
            '*' => {
                s.next(&c.input, i);
                UnorderedListType::Asterisk
            }
            '-' => {
                s.next(&c.input, i);
                UnorderedListType::Dash
            }
            '+' => {
                s.next(&c.input, i);
                UnorderedListType::Plus
            }
            other => {
                s.set_error(ParserError {
                    unexpected_tk: Syntax::Missing,
                    unexpected: format!("'{other}'"),
                    expected: vec!["*".to_owned(), "-".to_owned(), "+".to_owned()],
                });
                UnorderedListType::Plus
            }
        };
        if s.has_error() {
            s.set_pos(ini_pos);
            return;
        }
        after(c, s);
        if s.has_error() {
            s.set_pos(ini_pos);
            if fault(FAULT_ULM_NO_SPACE_SHRINKS) {
                s.shrink_stack(ini_sz);
            }
            return;
        }
        s.shrink_stack(ini_sz);
        s.set_pos(marker_pos);
        p(ty)(c, s);
    })
}
