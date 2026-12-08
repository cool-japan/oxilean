//! **Lists, description lists and block quotes** (W10 step V4 of track T-verso):
//! `skipUntilDedent`, `recoverUnindent` (`Lean/DocString/Parser.lean:1653-1660`) and, from the
//! block `mutual` block, `listItemFn` with `marker`, `descItemFn` with `colon`, `blockquoteFn`,
//! `unorderedListFn`, `orderedListFn` and `definitionListFn` (`:1681-1742`). Each function is
//! the port of the Lean declaration it names.
//!
//! Recursion the category depth guard does not see (decision N3.5): `listItemFn`, `descItemFn`
//! and `blockquoteFn` run `blocksFn` / `blocks1Fn`, which reach these functions again through
//! [`super::document::block_fn`]; every such level runs under
//! [`crate::native::guard::native_depth_guard`] there. The nested block parser is built when it
//! first runs (`lazy_once`): Lean's `partial def`s of one `mutual` block refer to each other,
//! and building them eagerly would never end.

use super::contexts::{block_trailing_ws, BlockCtxt, InlineCtxt};
use super::document::{blocks1_fn, blocks_fn};
use super::helpers::{
    as_token_fn, atomic_fn_prime, eat_spaces, ignore_fn, line_tail_ws_fn, opt_nl_ws, skip_fn,
    unless_line_end_consumed, ws_fallback, FAMILY,
};
use super::lines::skip_rest_of_line;
use super::list_lookahead::{lookahead_ordered_list_marker, lookahead_unordered_list_marker};
use super::markers::{
    only_block_openers, ordered_list_marker, unordered_list_marker, OrderedListType,
    UnorderedListType,
};
use super::paragraph::text_line_fn;
use super::position::{
    after_marker, check_indent, check_indent_eq, check_indent_ge, with_current_stack_size,
    with_position_here,
};
use super::recovery::{recover_at_err_pos, recover_skip};
use crate::engine::choice::{lookahead_fn, orelse_fn};
use crate::engine::repetition::{many1_fn, many_fn};
use crate::engine::sequence::{andthen_fn, node_fn};
use crate::name::Name;
use crate::native::faults;
use crate::native::registry::NatArg;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::token::basic::{ch_fn, take_while_fn};
use std::sync::{Arc, OnceLock};

/// Planted fault: [`skip_until_dedent`] requires one column more than `indent`.
pub const FAULT_DEDENT_OFF_BY_ONE: &str = "dedent-off-by-one";
/// Planted fault: [`recover_unindent`] runs `finish` without skipping the indented lines.
pub const FAULT_UNINDENT_NO_SKIP: &str = "unindent-no-skip";
/// Planted fault: `listItemFn.marker` does not look for the space or newline after the marker.
pub const FAULT_MARKER_NO_LOOKAHEAD: &str = "marker-no-lookahead";
/// Planted fault: `descItemFn` runs its body without `recoverSkip`.
pub const FAULT_DESC_BODY_NO_RECOVER: &str = "desc-body-no-recover";
/// Planted fault: `descItemFn.colon` does not look for the space after the colon.
pub const FAULT_COLON_NO_SPACE: &str = "colon-no-space";
/// Planted fault: `blockquoteFn` leaves out its final `wsFallback`.
pub const FAULT_QUOTE_NO_FALLBACK: &str = "quote-no-fallback";
/// Planted fault: `unorderedListFn` runs its items without `withPositionHere`.
pub const FAULT_UL_NO_POSITION: &str = "ul-no-position";
/// Planted fault: `orderedListFn` runs its items without `withPositionHere`.
pub const FAULT_OL_NO_POSITION: &str = "ol-no-position";
/// Planted fault: `definitionListFn`'s lookahead accepts a colon without the space after it.
pub const FAULT_DL_NO_SPACE: &str = "dl-no-space";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// A kind of `Lean.Doc.Parser` (`DocString/Syntax.lean`).
fn kind(short: &str) -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.{short}"))
}

/// A parser built by `make` the first time it runs and kept for the later runs: the reference of
/// one `partial def` of Lean's block `mutual` block to another (`blocksFn` inside a list item).
pub(super) fn lazy_once(make: impl Fn() -> ParserFn + Send + Sync + 'static) -> ParserFn {
    let cell: Arc<OnceLock<ParserFn>> = Arc::new(OnceLock::new());
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let p = cell.get_or_init(&make).clone();
        p(c, s)
    })
}

/// `takeWhileFn (· == ' ')`.
pub(super) fn spaces() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| take_while_fn(|ch| ch == ' ', c, s))
}

/// `skipUntilDedent indent` (`Parser.lean:1653-1655`): `skipRestOfLine >> manyFn (chFn ' ' >>
/// takeWhileFn (· == ' ') >> checkIndent indent >> skipRestOfLine)`.
pub fn skip_until_dedent(indent: NatArg) -> ParserFn {
    let indent = if fault(FAULT_DEDENT_OFF_BY_ONE) {
        NatArg::from(indent.word().saturating_add(1))
    } else {
        indent
    };
    andthen_fn(
        skip_rest_of_line(),
        many_fn(andthen_fn(
            ch_fn(' ', false),
            andthen_fn(
                spaces(),
                andthen_fn(check_indent(indent), skip_rest_of_line()),
            ),
        )),
    )
}

/// `recoverUnindent indent p finish` (`Parser.lean:1657-1660`): `recoverAtErrPos p (ignoreFn
/// (skipUntilDedent indent) >> finish)` (Lean's default `finish` is `skipFn`).
pub fn recover_unindent(indent: NatArg, p: ParserFn, finish: ParserFn) -> ParserFn {
    let recover = if fault(FAULT_UNINDENT_NO_SKIP) {
        finish
    } else {
        andthen_fn(ignore_fn(skip_until_dedent(indent)), finish)
    };
    recover_at_err_pos(p, recover)
}

/// `ListStyle` (`Parser.lean:1398-1402`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStyle {
    /// `ordered type`: numbered items.
    Ordered(OrderedListType),
    /// `unordered type`: bulleted items.
    Unordered(UnorderedListType),
}

/// `listItemFn.marker style` (`Parser.lean:1695-1700`): `checkIndentEq "list item marker" >>
/// (orderedListMarker type | unorderedListMarker type) >> ignoreFn (lookaheadFn (chFn ' ' <|>
/// chFn '\n'))`.
pub fn list_item_marker(style: ListStyle) -> ParserFn {
    let marker = match style {
        ListStyle::Ordered(ty) => ordered_list_marker(ty, Arc::new(skip_fn)),
        ListStyle::Unordered(ty) => unordered_list_marker(ty, Arc::new(skip_fn)),
    };
    let head = andthen_fn(check_indent_eq("list item marker"), marker);
    if fault(FAULT_MARKER_NO_LOOKAHEAD) {
        return head;
    }
    andthen_fn(
        head,
        ignore_fn(lookahead_fn(orelse_fn(
            ch_fn(' ', false),
            ch_fn('\n', false),
        ))),
    )
}

/// `listItemFn ctxt style` (`Parser.lean:1686-1693`): `nodeFn ListItem.item <| afterMarker
/// marker lineTailWsFn (blocksFn ctxt)`. Recursive through `blocksFn` (see the module).
pub fn list_item_fn(ctxt: &BlockCtxt, style: ListStyle) -> ParserFn {
    let inner = ctxt.clone();
    let contents = lazy_once(move || blocks_fn(&inner));
    node_fn(
        kind("ListItem.item"),
        after_marker(list_item_marker(style), Arc::new(line_tail_ws_fn), contents),
    )
}

/// `descItemFn.colon` (`Parser.lean:1714-1716`): `checkIndentEq "description list item" >>
/// asTokenFn (chFn ':' false) >> ignoreFn (lookaheadFn (chFn ' '))`.
pub fn desc_item_colon() -> ParserFn {
    let head = andthen_fn(
        check_indent_eq("description list item"),
        as_token_fn(ch_fn(':', false), Arc::new(skip_fn)),
    );
    if fault(FAULT_COLON_NO_SPACE) {
        return head;
    }
    andthen_fn(head, ignore_fn(lookahead_fn(ch_fn(' ', false))))
}

/// `descItemFn ctxt` (`Parser.lean:1702-1712`): `nodeFn DescItem.item <| withCurrentStackSize
/// fun base => afterMarker colon eatSpaces (textLineFn { baseColumn := ctxt.baseColumn }
/// (recordTrailing := true) >> wsFallback lineTailWsFn base >> recoverSkip (checkIndentGe
/// "description body" >> blocks1Fn ctxt) >> wsFallback lineTailWsFn base)`. Recursive through
/// `blocks1Fn` (see the module).
pub fn desc_item_fn(ctxt: &BlockCtxt) -> ParserFn {
    let term_ctxt = InlineCtxt {
        base_column: ctxt.base_column.word(),
        ..InlineCtxt::default()
    };
    let term = text_line_fn(&term_ctxt, true);
    let inner = ctxt.clone();
    let body_blocks = lazy_once(move || blocks1_fn(&inner));
    let body = andthen_fn(check_indent_ge("description body"), body_blocks);
    let body = if fault(FAULT_DESC_BODY_NO_RECOVER) {
        body
    } else {
        recover_skip(body)
    };
    node_fn(
        kind("DescItem.item"),
        with_current_stack_size(move |base| {
            let contents = andthen_fn(
                term.clone(),
                andthen_fn(
                    ws_fallback(Arc::new(line_tail_ws_fn), base),
                    andthen_fn(body.clone(), ws_fallback(Arc::new(line_tail_ws_fn), base)),
                ),
            );
            after_marker(desc_item_colon(), Arc::new(eat_spaces), contents)
        }),
    )
}

/// `blockquoteFn ctxt` (`Parser.lean:1718-1723`): `nodeFn Block.blockquote <|
/// withCurrentStackSize fun base => afterMarker (chFn '>') eatSpaces (blocksFn { ctxt with
/// topLevel := false }) >> wsFallback (unlessLineEndConsumed (eatSpaces >> optNlWs
/// (blockTrailingWs ctxt))) base`. Recursive through `blocksFn` (see the module).
pub fn blockquote_fn(ctxt: &BlockCtxt) -> ParserFn {
    let inner = BlockCtxt {
        top_level: false,
        ..ctxt.clone()
    };
    let contents = lazy_once(move || blocks_fn(&inner));
    let quote = after_marker(ch_fn('>', false), Arc::new(eat_spaces), contents);
    let tail = unless_line_end_consumed(andthen_fn(
        Arc::new(eat_spaces),
        opt_nl_ws(block_trailing_ws(ctxt)),
    ));
    node_fn(
        kind("Block.blockquote"),
        with_current_stack_size(move |base| {
            if fault(FAULT_QUOTE_NO_FALLBACK) {
                return quote.clone();
            }
            andthen_fn(quote.clone(), ws_fallback(tail.clone(), base))
        }),
    )
}

/// `withPositionHere p`, or `p` alone under the planted fault `id`.
fn items_here(id: &'static str, items: ParserFn) -> ParserFn {
    if fault(id) {
        items
    } else {
        with_position_here(items)
    }
}

/// `unorderedListFn ctxt` (`Parser.lean:1726-1729`): `nodeFn Block.ul <|
/// lookaheadUnorderedListMarker fun type => withPositionHere (many1Fn (listItemFn { ctxt with
/// topLevel := false } (.unordered type)))`.
pub fn unordered_list_fn(ctxt: &BlockCtxt) -> ParserFn {
    let inner = BlockCtxt {
        top_level: false,
        ..ctxt.clone()
    };
    node_fn(
        kind("Block.ul"),
        lookahead_unordered_list_marker(move |ty| {
            items_here(
                FAULT_UL_NO_POSITION,
                many1_fn(list_item_fn(&inner, ListStyle::Unordered(ty))),
            )
        }),
    )
}

/// `orderedListFn ctxt` (`Parser.lean:1732-1735`): `nodeFn Block.ol <|
/// lookaheadOrderedListMarker fun type _start => withPositionHere (many1Fn (listItemFn { ctxt
/// with topLevel := false } (.ordered type)))`.
pub fn ordered_list_fn(ctxt: &BlockCtxt) -> ParserFn {
    let inner = BlockCtxt {
        top_level: false,
        ..ctxt.clone()
    };
    node_fn(
        kind("Block.ol"),
        lookahead_ordered_list_marker(move |ty, _start| {
            items_here(
                FAULT_OL_NO_POSITION,
                many1_fn(list_item_fn(&inner, ListStyle::Ordered(ty))),
            )
        }),
    )
}

/// `definitionListFn ctxt` (`Parser.lean:1738-1742`): `nodeFn Block.dl <| atomicFn'
/// (onlyBlockOpeners >> ignoreFn (lookaheadFn (chFn ':' >> chFn ' '))) >> withPositionHere
/// (many1Fn (descItemFn { ctxt with topLevel := false }))`.
pub fn definition_list_fn(ctxt: &BlockCtxt) -> ParserFn {
    let look = if fault(FAULT_DL_NO_SPACE) {
        ch_fn(':', false)
    } else {
        andthen_fn(ch_fn(':', false), ch_fn(' ', false))
    };
    let check = atomic_fn_prime(andthen_fn(
        Arc::new(only_block_openers),
        ignore_fn(lookahead_fn(look)),
    ));
    let inner = BlockCtxt {
        top_level: false,
        ..ctxt.clone()
    };
    node_fn(
        kind("Block.dl"),
        andthen_fn(check, with_position_here(many1_fn(desc_item_fn(&inner)))),
    )
}
