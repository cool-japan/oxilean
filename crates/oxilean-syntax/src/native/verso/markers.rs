//! **Block starts, line ends, list markers, inline text and block openers of the Verso parser**
//! (`Lean/DocString/Parser.lean:553-744`; W10 step V1b of track T-verso): `atBlockStart`,
//! `onlyBlockOpeners`, `nl`, `lineEnd`, `pushMissing`, `strFn`, `OrderedListType`,
//! `UnorderedListType` with their `all`, `unorderedListMarker`, `orderedListMarker`,
//! `unorderedMarkersFn`, `numberingFn` (with their `go`), `inlineTextCharFn`, `blockOpenerFn`,
//! each the port of the Lean function it names. The `Ord` instances of the two list types are
//! called by no parser of the file (library API) and are not ported.

use super::helpers::{
    as_token_fn, at_least_fn, atomic_fn_prime, eat_spaces, expect_fn, skip_fn, FAMILY,
};
use crate::engine::choice::orelse_fn;
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::name::Name;
use crate::native::faults;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::Syntax;
use crate::token::basic::{ch_fn, satisfy_fn, take_while1_fn};
use std::sync::Arc;

/// Planted fault: [`at_block_start`] does not take a `)` after the digits.
pub const FAULT_BLOCK_START_NO_PAREN: &str = "block-start-no-paren";
/// Planted fault: [`str_fn`] reports its error where the mismatch is, not at its start.
pub const FAULT_STR_FN_ERROR_AT_MISMATCH: &str = "str-fn-error-at-mismatch";
/// Planted fault: [`inline_text_char_fn`] reports `![` at the bracket instead of at `!`.
pub const FAULT_BANG_ERROR_AT_BRACKET: &str = "bang-error-at-bracket";
/// Planted fault: the list markers build no `listMarker` node.
pub const FAULT_MARKER_NO_NODE: &str = "marker-no-node";
/// Planted fault: [`block_opener_fn`] takes an unordered list marker without the space after it.
pub const FAULT_OPENER_NO_SPACE: &str = "opener-no-space";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// `atBlockStart c s` (`Parser.lean:558-576`): whether the line of `s.pos` holds only spaces
/// and nestable block markers (`>`, `*`, `+`, `-`, digits with a `.` or `)`) before `s.pos`. The
/// scan starts at the line start of the file map and runs while the offset is before `s.pos`,
/// before the end of the text and before `c.endPos`; a digit run stops at `s.pos` but a `.` or
/// `)` at `s.pos` is still taken; digits up to the end of the text give `false`.
pub fn at_block_start(c: &ParserContext, s: &ParserState) -> bool {
    let file_map = c.input.file_map();
    let line_start = file_map.line_start(file_map.to_position(s.pos).line);
    let text = c.input.input_string();
    let at_end = |i: usize| i >= text.len();
    let get = |i: usize| text.get(i..).and_then(|t| t.chars().next()).unwrap_or('A');
    let end_pos = c.input.end_pos().byte_idx();
    let pos = s.pos.byte_idx();
    let mut iter = line_start.byte_idx();
    while iter < pos && !at_end(iter) && iter < end_pos {
        let ch = get(iter);
        if ch.is_ascii_digit() {
            while !at_end(iter) && get(iter).is_ascii_digit() && iter < pos {
                iter += get(iter).len_utf8();
            }
            if at_end(iter) {
                return false;
            }
            let next = get(iter);
            if next == '.' || (next == ')' && !fault(FAULT_BLOCK_START_NO_PAREN)) {
                iter += 1;
            }
        } else if matches!(ch, ' ' | '>' | '*' | '+' | '-') {
            iter += 1;
        } else {
            return false;
        }
    }
    true
}

/// `onlyBlockOpeners` (`Parser.lean:578-580`): fails with `beginning of line or sequence of
/// nestable block openers` (at the current position) unless [`at_block_start`].
pub fn only_block_openers(c: &ParserContext, s: &mut ParserState) {
    if !at_block_start(c, s) {
        let pos = s.pos;
        s.mk_error_at(
            "beginning of line or sequence of nestable block openers",
            pos,
            None,
        );
    }
}

/// `nl` (`Parser.lean:582`): `satisfyFn (· == '\n') "newline"`.
pub fn nl(c: &ParserContext, s: &mut ParserState) {
    satisfy_fn(|ch| ch == '\n', "newline", c, s);
}

/// `lineEnd` (`Parser.lean:587-589`): nothing at the end of the input, otherwise
/// `expectFn (· == '\n') "newline"`.
pub fn line_end(c: &ParserContext, s: &mut ParserState) {
    if !c.input.at_end(s.pos) {
        expect_fn(|ch| ch == '\n', "newline")(c, s);
    }
}

/// `pushMissing` (`Parser.lean:591-592`): pushes `missing`.
pub fn push_missing(_: &ParserContext, s: &mut ParserState) {
    s.push_syntax(Syntax::Missing);
}

/// `strFn str` (`Parser.lean:594-605`): `asTokenFn` of the characters of `str`, each read by
/// `satisfyFn` (also after a failure, at the same position); any error at the end becomes
/// `'{str}'` at the start with the stack as it was (and one `missing`).
pub fn str_fn(str: &str) -> ParserFn {
    let str = str.to_owned();
    let inner: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        let ini_sz = s.stx_stack.size();
        for ch in str.chars() {
            satisfy_fn(|d| d == ch, &ch.to_string(), c, s);
        }
        if s.has_error() {
            let pos = if fault(FAULT_STR_FN_ERROR_AT_MISMATCH) {
                s.pos
            } else {
                ini_pos
            };
            s.mk_error_at(&format!("'{str}'"), pos, Some(ini_sz));
        }
    });
    as_token_fn(inner, Arc::new(skip_fn))
}

/// `OrderedListType` (`Parser.lean:609-614`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderedListType {
    /// `numDot`: items like `1.`.
    NumDot,
    /// `parenAfter`: items like `1)`.
    ParenAfter,
}

/// `OrderedListType.all` (`Parser.lean:623-624`).
pub const ORDERED_LIST_TYPES: &[OrderedListType] =
    &[OrderedListType::NumDot, OrderedListType::ParenAfter];

/// `UnorderedListType` (`Parser.lean:632-639`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnorderedListType {
    /// `asterisk`: items like `*`.
    Asterisk,
    /// `dash`: items like `-`.
    Dash,
    /// `plus`: items like `+`.
    Plus,
}

/// `UnorderedListType.all` (`Parser.lean:651-652`).
pub const UNORDERED_LIST_TYPES: &[UnorderedListType] = &[
    UnorderedListType::Asterisk,
    UnorderedListType::Dash,
    UnorderedListType::Plus,
];

/// `` ``listMarker `` (`Lean/DocString/Syntax.lean`): the kind of a list marker.
pub fn list_marker_kind() -> Name {
    Name::dotted("Lean.Doc.Parser.listMarker")
}

/// `nodeFn ``listMarker p` (no node under the planted fault [`FAULT_MARKER_NO_NODE`]).
fn list_marker_node(p: ParserFn) -> ParserFn {
    let node = node_fn(list_marker_kind(), p.clone());
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_MARKER_NO_NODE) {
            p(c, s)
        } else {
            node(c, s)
        }
    })
}

/// `unorderedListMarker type trailing` (`Parser.lean:657-664`): `nodeFn ``listMarker (asTokenFn
/// (chFn '*' | '-' | '+') trailing)`.
pub fn unordered_list_marker(ty: UnorderedListType, trailing: ParserFn) -> ParserFn {
    let ch = match ty {
        UnorderedListType::Asterisk => '*',
        UnorderedListType::Dash => '-',
        UnorderedListType::Plus => '+',
    };
    list_marker_node(as_token_fn(ch_fn(ch, false), trailing))
}

/// `orderedListMarker type trailing` (`Parser.lean:666-672`): `nodeFn ``listMarker (asTokenFn
/// (takeWhile1Fn (·.isDigit) "digits" >> chFn '.' | ')') trailing)`.
pub fn ordered_list_marker(ty: OrderedListType, trailing: ParserFn) -> ParserFn {
    let close = match ty {
        OrderedListType::NumDot => '.',
        OrderedListType::ParenAfter => ')',
    };
    let digits: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        take_while1_fn(|ch| ch.is_ascii_digit(), "digits", c, s)
    });
    list_marker_node(as_token_fn(
        andthen_fn(digits, ch_fn(close, false)),
        trailing,
    ))
}

/// `fun _ s => s.mkError "no list type"`: the `go` of the two marker functions on `[]`.
fn no_list_type(_: &ParserContext, s: &mut ParserState) {
    s.mk_error("no list type");
}

/// `unorderedMarkersFn.go types` (`Parser.lean:676-679`): `atomicFn'` of each marker (default
/// trailing `skipFn`), the alternatives joined by `<|>` in the order of `types`.
pub fn unordered_markers_go(types: &[UnorderedListType]) -> ParserFn {
    match types {
        [] => Arc::new(no_list_type),
        [x] => atomic_fn_prime(unordered_list_marker(*x, Arc::new(skip_fn))),
        [x, xs @ ..] => orelse_fn(
            atomic_fn_prime(unordered_list_marker(*x, Arc::new(skip_fn))),
            unordered_markers_go(xs),
        ),
    }
}

/// `unorderedMarkersFn` (`Parser.lean:674`): `atomicFn' (go UnorderedListType.all)`.
pub fn unordered_markers_fn() -> ParserFn {
    atomic_fn_prime(unordered_markers_go(UNORDERED_LIST_TYPES))
}

/// `numberingFn.go types` (`Parser.lean:683-686`), as [`unordered_markers_go`].
pub fn numbering_go(types: &[OrderedListType]) -> ParserFn {
    match types {
        [] => Arc::new(no_list_type),
        [x] => atomic_fn_prime(ordered_list_marker(*x, Arc::new(skip_fn))),
        [x, xs @ ..] => orelse_fn(
            atomic_fn_prime(ordered_list_marker(*x, Arc::new(skip_fn))),
            numbering_go(xs),
        ),
    }
}

/// `numberingFn` (`Parser.lean:681`): `atomicFn' (go OrderedListType.all)`.
pub fn numbering_fn() -> ParserFn {
    atomic_fn_prime(numbering_go(ORDERED_LIST_TYPES))
}

/// `inlineTextCharFn` (`Parser.lean:692-729`): one character of inline text. `\` takes the
/// next character whatever it is; a newline and the characters `*_[]{}` and `` ` `` are errors;
/// `![`, `` $` `` and `` $$` `` are errors at the first character; at the end of the input
/// `unexpected end of input` (also after `\`).
pub fn inline_text_char_fn(c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    if c.input.at_end(i) {
        s.mk_eoi_error(Vec::new());
        return;
    }
    let curr = c.input.get(i);
    match curr {
        '\\' => {
            s.next(&c.input, i);
            let i = s.pos;
            if c.input.at_end(i) {
                s.mk_eoi_error(Vec::new());
            } else {
                s.next(&c.input, i);
            }
        }
        '\n' => s.mk_unexpected_error_at("unexpected newline", i),
        '*' | '_' | '[' | ']' | '{' | '}' | '`' => {
            s.set_pos(i);
            s.mk_unexpected_error(
                &format!("unexpected '{curr}' (use '\\{curr}' to escape)"),
                vec!["text".to_owned()],
                true,
            );
        }
        '!' => {
            s.next(&c.input, i);
            let i2 = s.pos;
            if !c.input.at_end(i2) && c.input.get(i2) == '[' {
                let at = if fault(FAULT_BANG_ERROR_AT_BRACKET) {
                    i2
                } else {
                    i
                };
                s.mk_unexpected_error_at("![", at);
            }
        }
        '$' => {
            s.next(&c.input, i);
            let i2 = s.pos;
            if c.input.at_end(i2) {
                return;
            }
            let ch = c.input.get(i2);
            if ch == '`' {
                s.mk_unexpected_error_at("$`", i);
            } else if ch == '$' {
                s.next(&c.input, i2);
                let i3 = s.pos;
                if !c.input.at_end(i3) && c.input.get(i3) == '`' {
                    s.mk_unexpected_error_at("$$`", i);
                }
            }
        }
        _ => s.next(&c.input, i),
    }
}

/// `atomicFn' (p >> chFn ' ')`.
fn then_space(p: ParserFn) -> ParserFn {
    atomic_fn_prime(andthen_fn(p, ch_fn(' ', false)))
}

/// `blockOpenerFn` (`Parser.lean:735-744`): `atomicFn' (eatSpaces >> alternatives)`, the
/// alternatives (each under `atomicFn'`, joined by the right-associative `<|>`) an unordered
/// list marker and a space, a numbering and a space, `: `, at least three `:`, at least three
/// `` ` ``, `%%%`, `>`.
pub fn block_opener_fn() -> ParserFn {
    let unordered = if fault(FAULT_OPENER_NO_SPACE) {
        atomic_fn_prime(unordered_markers_fn())
    } else {
        then_space(unordered_markers_fn())
    };
    let alternatives = vec![
        unordered,
        then_space(numbering_fn()),
        atomic_fn_prime(str_fn(": ")),
        atomic_fn_prime(at_least_fn(3, ch_fn(':', false))),
        atomic_fn_prime(at_least_fn(3, ch_fn('`', false))),
        atomic_fn_prime(str_fn("%%%")),
        atomic_fn_prime(ch_fn('>', false)),
    ];
    let choice = alternatives
        .into_iter()
        .rev()
        .reduce(|rest, p| orelse_fn(p, rest))
        .unwrap_or_else(|| Arc::new(skip_fn));
    atomic_fn_prime(andthen_fn(Arc::new(eat_spaces), choice))
}
