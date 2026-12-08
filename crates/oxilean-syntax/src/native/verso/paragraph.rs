//! **Text lines, paragraphs and headers of the Verso parser** (W10 step V2 of track T-verso):
//! `textFn` (`Lean/DocString/Parser.lean:1235-1238`), `delimitedInlineFn` (`:1329-1333`),
//! `inlineFn` (`:1338-1339`), `textLineFn` (`:1346-1386`), `paraFn` (`:1749-1774`) and
//! `headerFn` (`:1777-1809`), each the port of the Lean declaration it names. The alternatives
//! of `delimitedInlineFn` were stubs (decision N6.3, the stub rule) until
//! steps V3a and V3b ported them (V3a: emphasis, bold, code and math, [`super::inline`]; V3b:
//! roles, images, links and footnotes, [`super::links`]).
//!
//! Recursion the category depth guard does not see (decision N3.5): every nesting of inline
//! elements (`emphFn`, `boldFn`, `linkFn`, `roleFn` → `inlineFn`) passes through [`inline_fn`],
//! which runs under [`crate::native::guard::native_depth_guard`].

use super::contexts::{linebreak_fn, linebreak_kind, BlockCtxt, InlineCtxt};
use super::doc_start::{at_base_column, bol};
use super::helpers::{
    as_token_fn, consumed_line_end, eat_spaces, expect_fn, expected_fn, skip_fn, substring_all,
    FAMILY,
};
use super::inline;
use super::lines::{block_tail_ws, skip_ch_fn};
use super::links;
use super::markers::{at_block_start, block_opener_fn, inline_text_char_fn};
use super::position::with_start_pos;
use crate::engine::choice::{lookahead_fn, not_followed_by_fn, orelse_fn};
use crate::engine::repetition::many1_fn;
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::name::Name;
use crate::native::faults;
use crate::native::guard::native_depth_guard;
use crate::parser::{ParserContext, ParserError, ParserFn, ParserState};
use crate::syntax::{kinds, BytePos, Syntax};
use crate::token::basic::take_while_fn;
use crate::token::classes::is_whitespace;
use std::sync::Arc;

/// Planted fault: [`text_line_fn`] with `recordTrailing` does not restore after a later inline
/// that fails without consuming.
pub const FAULT_TEXT_LINE_NO_RESTORE: &str = "text-line-no-restore";
/// Planted fault: [`para_fn`] accepts a paragraph of blank inlines (`guardContent` skipped).
pub const FAULT_PARA_NO_GUARD: &str = "para-no-guard";
/// Planted fault: [`header_fn`]'s `checkNonIndented` keeps the marker on the stack.
pub const FAULT_HEADER_KEEPS_MARKER: &str = "header-keeps-marker";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// A kind of `Lean.Doc.Parser` (`DocString/Syntax.lean`).
fn kind(short: &str) -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.{short}"))
}

/// `textFn ctxt` (`Parser.lean:1235-1238`): `nodeFn Inline.text <| nodeFn versoTextKind <|
/// asTokenFn (many1Fn inlineTextCharFn) ctxt.tail`.
pub fn text_fn(ctxt: &InlineCtxt) -> ParserFn {
    node_fn(
        kind("Inline.text"),
        node_fn(
            kind("versoText"),
            as_token_fn(many1_fn(Arc::new(inline_text_char_fn)), ctxt.tail.clone()),
        ),
    )
}

/// `delimitedInlineFn ctxt` (`Parser.lean:1329-1333`): `expectedFn "'_'" (emphFn ctxt) <|>
/// expectedFn "'*'" (boldFn ctxt) <|> expectedFn "'`'" (codeFn ctxt) <|> mathFn ctxt <|>
/// expectedFn "'{'" (roleFn ctxt) <|> imageFn ctxt.tail <|> linkFn ctxt <|> footnoteFn ctxt`;
/// since step V3a the first four alternatives are ported ([`inline`]), since step V3b the
/// others ([`links`]).
pub fn delimited_inline_fn(ctxt: &InlineCtxt) -> ParserFn {
    let alternatives = [
        expected_fn("'_'", inline::emph_fn(ctxt)),
        expected_fn("'*'", inline::bold_fn(ctxt)),
        expected_fn("'`'", inline::code_fn(ctxt)),
        inline::math_fn(ctxt),
        expected_fn("'{'", links::role_fn(ctxt)),
        links::image_fn(ctxt.tail.clone()),
        links::link_fn(ctxt),
        links::footnote_fn(ctxt),
    ];
    or_chain(alternatives.into_iter())
}

/// `p₁ <|> p₂ <|> …` (Lean's `<|>` on parser functions, `orelseFn`).
fn or_chain(mut ps: impl Iterator<Item = ParserFn>) -> ParserFn {
    let first = ps.next().unwrap_or_else(|| Arc::new(skip_fn));
    ps.fold(first, orelse_fn)
}

/// `inlineFn ctxt` (`Parser.lean:1338-1339`): `textFn ctxt <|> expectedFn "newline"
/// (linebreakFn ctxt) <|> delimitedInlineFn ctxt`, one level of
/// [`native_depth_guard`] (decision N3.5).
pub fn inline_fn(ctxt: &InlineCtxt) -> ParserFn {
    let p = or_chain(
        [
            text_fn(ctxt),
            expected_fn("newline", linebreak_fn(ctxt)),
            delimited_inline_fn(ctxt),
        ]
        .into_iter(),
    );
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        native_depth_guard(c, s, |c, s| p(c, s));
    })
}

/// `textLineFn ctxt recordTrailing` (`Parser.lean:1346-1386`): without `recordTrailing`
/// `many1Fn (inlineFn ctxt)`; with it, Lean's loop over the inlines with the tail
/// `blockTailWs ctxt.allowNewlines`, wrapped in a null node.
pub fn text_line_fn(ctxt: &InlineCtxt, record_trailing: bool) -> ParserFn {
    if !record_trailing {
        return many1_fn(inline_fn(ctxt));
    }
    let ctxt = InlineCtxt {
        tail: block_tail_ws(ctxt.allow_newlines),
        ..ctxt.clone()
    };
    let inline = inline_fn(&ctxt);
    let linebreak = node_fn(
        linebreak_kind(),
        as_token_fn(skip_ch_fn('\n'), Arc::new(eat_spaces)),
    );
    let allow_newlines = ctxt.allow_newlines;
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        let mut first = true;
        loop {
            let it_sz = s.stack_size();
            let it_pos = s.pos;
            let it_rec = s.recovered_errors.len();
            inline(c, s);
            if s.has_error() {
                if s.pos == it_pos && !first && !fault(FAULT_TEXT_LINE_NO_RESTORE) {
                    s.restore(it_sz, it_pos);
                }
                break;
            }
            if s.pos == it_pos {
                s.mk_unexpected_error(
                    "invalid 'many' parser combinator application, parser did not consume anything",
                    Vec::new(),
                    true,
                );
                break;
            }
            first = false;
            if s.recovered_errors.len() == it_rec {
                if c.input.at_end(s.pos) {
                    break;
                } else if c.input.get(s.pos) == '\n' {
                    if allow_newlines {
                        linebreak(c, s);
                    } else {
                        break;
                    }
                } else if consumed_line_end(c, s) {
                    break;
                }
            } else if consumed_line_end(c, s) {
                break;
            }
        }
        s.mk_node(kinds::null().clone(), ini_sz);
    })
}

/// `paraFn.blankInline` (`Parser.lean:1771-1774`): the inline's substring without leading and
/// trailing whitespace is all whitespace; an inline without a substring is not blank.
fn blank_inline(c: &ParserContext, s: &mut ParserState, stx: &Syntax) -> bool {
    match stx.get_substring(false, false) {
        Some(span) => substring_all(c, s, span, is_whitespace),
        None => false,
    }
}

/// `paraFn.guardContent base startPos` (`Parser.lean:1759-1769`): succeeds when an element of
/// the stack above `base` (a null node's children, or the element itself) is not blank;
/// otherwise restores to `base` / `startPos` and fails with `paragraph content`.
fn guard_content(base: usize, start_pos: BytePos) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_PARA_NO_GUARD) {
            return;
        }
        let mut i = base;
        while i < s.stack_size() {
            let element = s.stx_stack.get(i).cloned().unwrap_or(Syntax::Missing);
            let inlines: Vec<Syntax> = if element.get_kind() == *kinds::null() {
                element.get_args().to_vec()
            } else {
                vec![element]
            };
            for inline in &inlines {
                if !blank_inline(c, s, inline) {
                    return;
                }
            }
            i += 1;
        }
        s.restore(base, start_pos);
        s.mk_error("paragraph content");
    })
}

/// `paraFn ctxt` (`Parser.lean:1749-1758`): `nodeFn Block.para <| notBlockOpener >>
/// textLineFn { baseColumn := ctxt.baseColumn } (recordTrailing := ctxt.recordTrailing) >>
/// guardContent base startPos`, where `notBlockOpener` is `notFollowedByFn blockOpenerFn "block
/// opener"` at a block start ([`at_block_start`]) and `skipFn` elsewhere.
pub fn para_fn(ctxt: &BlockCtxt) -> ParserFn {
    let line = text_line_fn(
        &InlineCtxt {
            base_column: ctxt.base_column.word(),
            ..InlineCtxt::default()
        },
        ctxt.record_trailing,
    );
    let not_opener = not_followed_by_fn(block_opener_fn(), "block opener");
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let base = s.stack_size();
        let start_pos = s.pos;
        let not_block_opener: ParserFn = if at_block_start(c, s) {
            not_opener.clone()
        } else {
            Arc::new(skip_fn)
        };
        node_fn(
            kind("Block.para"),
            andthen_fn(
                not_block_opener,
                andthen_fn(line.clone(), guard_content(base, start_pos)),
            ),
        )(c, s);
    })
}

/// `headerFn ctxt` (`Parser.lean:1777-1809`): `nodeFn Block.header <| inUnindentedBlock >>
/// withStartPos fun markerPos => bol ctxt >> nodeFn headerMarker (asTokenFn (many1Fn (skipChFn
/// '#')) (skipChFn ' ' >> takeWhileFn (· == ' '))) >> checkNonIndented markerPos >> lookaheadFn
/// (expectFn (· != '\n') "header text") >> textLineFn { allowNewlines := false, baseColumn :=
/// ctxt.baseColumn } (recordTrailing := ctxt.recordTrailing)`.
pub fn header_fn(ctxt: &BlockCtxt) -> ParserFn {
    let indent_msg = format!("'#' (header) to start at column {}", ctxt.base_column);
    let base_column = ctxt.base_column.word();
    let in_unindented_block: ParserFn = {
        let indent_msg = indent_msg.clone();
        Arc::new(move |c: &ParserContext, s: &mut ParserState| {
            if let Some(pos) = c.cacheable.saved_pos {
                if c.input.file_map().to_position(pos).column > base_column {
                    let here = s.pos;
                    s.mk_error_at(&indent_msg, here, None);
                }
            }
        })
    };
    let spaces: ParserFn =
        Arc::new(|c: &ParserContext, s: &mut ParserState| take_while_fn(|ch| ch == ' ', c, s));
    let marker = node_fn(
        kind("headerMarker"),
        as_token_fn(
            many1_fn(skip_ch_fn('#')),
            andthen_fn(skip_ch_fn(' '), spaces),
        ),
    );
    let text_line = text_line_fn(
        &InlineCtxt {
            allow_newlines: false,
            base_column,
            ..InlineCtxt::default()
        },
        ctxt.record_trailing,
    );
    let header_text = lookahead_fn(expect_fn(|ch| ch != '\n', "header text"));
    let bol_p = bol(ctxt);
    let check_ctxt = ctxt.clone();
    let body = with_start_pos(move |marker_pos| {
        let check_ctxt = check_ctxt.clone();
        let indent_msg = indent_msg.clone();
        let check_non_indented: ParserFn =
            Arc::new(move |c: &ParserContext, s: &mut ParserState| {
                if at_base_column(&check_ctxt, c, marker_pos) {
                    return;
                }
                let marker = s.stx_stack.back().cloned().unwrap_or(Syntax::Missing);
                if !fault(FAULT_HEADER_KEEPS_MARKER) {
                    s.pop_syntax();
                }
                s.set_error(ParserError {
                    unexpected_tk: marker.get_arg(0).clone(),
                    unexpected: String::new(),
                    expected: vec![indent_msg.clone()],
                });
            });
        andthen_fn(
            bol_p.clone(),
            andthen_fn(
                marker.clone(),
                andthen_fn(
                    check_non_indented,
                    andthen_fn(header_text.clone(), text_line.clone()),
                ),
            ),
        )
    });
    node_fn(kind("Block.header"), andthen_fn(in_unindented_block, body))
}
