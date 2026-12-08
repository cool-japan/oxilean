//! **The skeleton of the Verso body parser** (W10 step V2 of track T-verso): `blockFn`,
//! `blocksFn`, `blocks1Fn`, `earlyStopErrorFn` and `documentFn`
//! (`Lean/DocString/Parser.lean:2047-2160`) and the doc comment wrapper `versoCommentBodyFn`
//! (`Lean/Parser/Term.lean:72-113`; its closer `docCommentCloseFn`, `:63-70`, is the comment
//! family's [`crate::native::comment::doc_comment_close_fn`], the same Lean function), each the
//! port of the Lean declaration it names. The block alternatives of step V5 were the stubs of
//! the stub rule (decision N6.3) until V5 ported them ([`super::commands`]).
//!
//! Recursion the category depth guard does not see (decision N3.5): every nesting of blocks
//! (`blocksFn` → `blockFn` → `listItemFn` / `blockquoteFn` / `directiveFn` → `blocksFn`) passes
//! through [`block_fn`], which runs under [`crate::native::guard::native_depth_guard`].

use super::contexts::{block_sep_fallback, BlockCtxt};
use super::doc_start::{block_ctxt_for_doc_string, set_start_leading};
use super::helpers::{
    doc_end_ws, eat_spaces, expected_fn, ignore_fn, line_tail_ws_fn, prev, ws_fallback, FAMILY,
};
use super::paragraph::{header_fn, para_fn};
use super::position::{check_indent_ge, with_no_position};
use super::{blocks, code_directive, commands};
use crate::engine::choice::orelse_fn;
use crate::engine::repetition::{sep_by1_fn, sep_by_fn};
use crate::engine::sequence::andthen_fn;
use crate::name::Name;
use crate::native::comment::doc_comment_close_fn;
use crate::native::faults;
use crate::native::guard::native_depth_guard;
use crate::native::nested::run_fresh_state;
use crate::parser::{ParserContext, ParserError, ParserFn, ParserState, RecoveredError};
use crate::syntax::{BytePos, SourceInfo, Span, Syntax};
use crate::token::trivia::finish_comment_block;
use std::sync::Arc;

/// Planted fault (named by the design, N7 G-ORC): [`early_stop_error_fn`] reruns `blockFn` on
/// the outer state instead of a fresh one (its stack, its recovered errors, its position move).
pub const FAULT_EARLY_STOP_OUTER_STATE: &str = "early-stop-outer-state";
/// Planted fault: [`verso_comment_body_fn`] keeps the document's recovered errors instead of
/// Planted fault (step V3a, deferred from V2): [`early_stop_error_fn`] sets the error even when a
/// recovered error is at its position.
pub const FAULT_EARLY_STOP_IGNORES_RECOVERED: &str = "early-stop-ignores-recovered";
/// restoring the initial ones.
pub const FAULT_VCB_KEEPS_DOC_ERRORS: &str = "vcb-keeps-doc-errors";
/// Planted fault: [`block_fn`]'s `noTabs` records no recovered error for the tab.
pub const FAULT_NO_TABS_SILENT: &str = "no-tabs-silent";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// The message `blockFn` gives when no alternative applies (`Parser.lean:2058`).
const BLOCK_OPENER_MSG: &str =
    "block opener (at line start: '#', '>', ':', '*', '-', '+', '1.', '```', '%%%', '{…}')";

/// `blockFn.skipBlank` (`Parser.lean:2093-2106`): skips spaces and tabs through the last newline
/// of the run; the position ends after that newline (or where it was).
fn skip_blank(c: &ParserContext, s: &mut ParserState) {
    let mut keep = s.pos;
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            break;
        }
        let ch = c.input.get(i);
        if ch == ' ' || ch == '\t' {
            s.next(&c.input, i);
        } else if ch == '\n' {
            s.next(&c.input, i);
            keep = s.pos;
        } else {
            break;
        }
    }
    s.set_pos(keep);
}

/// `blockFn.noTabs` (`Parser.lean:2076-2087`): looks past the spaces (`eatSpaces` on a copy);
/// at a tab, skips it with [`skip_blank`] and records the recovered error "tabs are not allowed;
/// please configure your editor to expand them" at the tab with the stack after the skip;
/// otherwise the state unchanged.
fn no_tabs(c: &ParserContext, s: &mut ParserState) {
    let ini_pos = s.pos;
    eat_spaces(c, s);
    let tab_pos = s.pos;
    s.set_pos(ini_pos);
    if c.input.at_end(tab_pos) || c.input.get(tab_pos) != '\t' {
        return;
    }
    let error = ParserError {
        unexpected: "tabs are not allowed; please configure your editor to expand them".to_owned(),
        ..ParserError::default()
    };
    s.set_pos(tab_pos);
    s.next(&c.input, tab_pos);
    skip_blank(c, s);
    if !fault(FAULT_NO_TABS_SILENT) {
        s.recovered_errors.push(RecoveredError {
            pos: tab_pos,
            stack: s.stx_stack.clone(),
            error,
        });
    }
}

/// `blockFn c` (`Parser.lean:2047-2062`): `noTabs >> checkIndentGe "block" >>
/// withTrailingFallback (expectedFn "block opener (…)" (blockCommandFn c <|> unorderedListFn c
/// <|> orderedListFn c <|> definitionListFn c <|> headerFn c <|> codeBlockFn c <|> directiveFn c
/// <|> blockquoteFn c <|> linkRefFn c <|> footnoteRefFn c <|> metadataBlockFn c) <|> paraFn c)`,
/// one level of [`native_depth_guard`] (decision N3.5). In step V2 every alternative but
/// `headerFn` and `paraFn` was a stub (the stub rule); step V4 ported the lists, the definition
/// list, the code block, the directive and the block quote ([`blocks`], [`code_directive`]);
/// step V5 `blockCommandFn`, `linkRefFn`, `footnoteRefFn` and `metadataBlockFn` ([`commands`]).
pub fn block_fn(ctxt: &BlockCtxt) -> ParserFn {
    let alternatives = [
        commands::block_command_fn(ctxt),
        blocks::unordered_list_fn(ctxt),
        blocks::ordered_list_fn(ctxt),
        blocks::definition_list_fn(ctxt),
        header_fn(ctxt),
        code_directive::code_block_fn(ctxt),
        code_directive::directive_fn(ctxt),
        blocks::blockquote_fn(ctxt),
        commands::link_ref_fn(ctxt),
        commands::footnote_ref_fn(ctxt),
        commands::metadata_block_fn(ctxt),
    ];
    let mut it = alternatives.into_iter();
    let first = it
        .next()
        .unwrap_or_else(|| Arc::new(super::helpers::skip_fn));
    let openers = it.fold(first, orelse_fn);
    let block = orelse_fn(expected_fn(BLOCK_OPENER_MSG, openers), para_fn(ctxt));
    let record_trailing = ctxt.record_trailing;
    // `withTrailingFallback block`.
    let with_trailing_fallback: ParserFn =
        Arc::new(move |c: &ParserContext, s: &mut ParserState| {
            if !record_trailing {
                block(c, s);
                return;
            }
            let base = s.stack_size();
            block(c, s);
            if s.has_error() {
                return;
            }
            block_sep_fallback(base)(c, s);
        });
    let p = andthen_fn(
        Arc::new(no_tabs),
        andthen_fn(check_indent_ge("block"), with_trailing_fallback),
    );
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        native_depth_guard(c, s, |c, s| p(c, s));
    })
}

/// `blocksFn c` (`Parser.lean:2113-2115`): `sepByFn true (blockFn { c with recordTrailing :=
/// true }) (blockSepFallback base)` with `base` the stack size at the start.
pub fn blocks_fn(ctxt: &BlockCtxt) -> ParserFn {
    let block = block_fn(&BlockCtxt {
        record_trailing: true,
        ..ctxt.clone()
    });
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let base = s.stack_size();
        sep_by_fn(true, block.clone(), block_sep_fallback(base))(c, s);
    })
}

/// `blocks1Fn c` (`Parser.lean:2120-2122`): as [`blocks_fn`] with `sepBy1Fn`.
pub fn blocks1_fn(ctxt: &BlockCtxt) -> ParserFn {
    let block = block_fn(&BlockCtxt {
        record_trailing: true,
        ..ctxt.clone()
    });
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let base = s.stack_size();
        sep_by1_fn(true, block.clone(), block_sep_fallback(base))(c, s);
    })
}

/// `earlyStopErrorFn ctxt` (`Parser.lean:2126-2141`): at the end of the input the state
/// unchanged; otherwise `blockFn ctxt` reruns on a fresh state at the stop position
/// ([`run_fresh_state`], decision N3.2), and its error and error position (or, when it
/// succeeds, `unexpected '<char>'` at the stop position) become the state's, unless a recovered
/// error is at that position.
pub fn early_stop_error_fn(ctxt: &BlockCtxt) -> ParserFn {
    let block = block_fn(ctxt);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if c.input.at_end(s.pos) {
            return;
        }
        let stop_pos = s.pos;
        let (rerun_error, rerun_pos) = if fault(FAULT_EARLY_STOP_OUTER_STATE) {
            block(c, s);
            (s.error_msg.take(), s.pos)
        } else {
            let rerun = run_fresh_state(&block, c, s.pos, s);
            (rerun.error_msg, rerun.pos)
        };
        s.pos = stop_pos;
        let (err_pos, error) = match rerun_error {
            Some(e) => (rerun_pos, e),
            None => (
                s.pos,
                ParserError {
                    unexpected: format!("unexpected '{}'", c.input.get(s.pos)),
                    ..ParserError::default()
                },
            ),
        };
        if !fault(FAULT_EARLY_STOP_IGNORES_RECOVERED)
            && s.recovered_errors.iter().any(|r| r.pos == err_pos)
        {
            return;
        }
        s.error_msg = Some(error);
        s.pos = err_pos;
    })
}

/// The kind `Lean.Doc.Parser.document` (`DocString/Syntax.lean`; built at `Parser.lean:2158`).
fn document_kind() -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.{}", "document"))
}

/// `documentFn blockContext` (`Parser.lean:2151-2160`): `withNoPosition <| ignoreFn lineTailWsFn
/// >> blocksFn blockContext >> wsFallback docEndWs base >> earlyStopErrorFn blockContext`; on
/// success a `document` node over the blocks whose first token's leading whitespace starts at
/// the start position ([`set_start_leading`]).
pub fn document_fn(ctxt: &BlockCtxt) -> ParserFn {
    let blocks = blocks_fn(ctxt);
    let early_stop = early_stop_error_fn(ctxt);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let start_pos = s.pos;
        let base = s.stack_size();
        let body = andthen_fn(
            ignore_fn(Arc::new(line_tail_ws_fn)),
            andthen_fn(
                blocks.clone(),
                andthen_fn(ws_fallback(Arc::new(doc_end_ws), base), early_stop.clone()),
            ),
        );
        with_no_position(body)(c, s);
        if s.has_error() {
            return;
        }
        s.mk_node(document_kind(), base);
        let top = s.stx_stack.back().cloned().unwrap_or(Syntax::Missing);
        s.pop_syntax();
        s.push_syntax(set_start_leading(start_pos, &top));
    })
}

/// The kind `Lean.Doc.parseFailureKind` = `Lean.Doc.Parser.parseFailure`
/// (`DocString/Syntax.lean:136`).
fn parse_failure_kind() -> Name {
    Name::dotted(&format!("Lean.Doc.Parser.{}", "parseFailure"))
}

/// `versoCommentBodyFn` (`Lean/Parser/Term.lean:72-113`): the opener's position from the top of
/// the stack (an empty stack or a top without position: `internal error: expected the
/// documentation comment's opening delimiter`); `finishCommentBlock (pushMissingOnError := true)
/// 1`; then the document under the end position moved before `-/`, with the block context of
/// `BlockCtxt.forDocString` and no recovered errors; any error, recovered error or early stop
/// becomes a `parseFailure` node over the whole body; the initial recovered errors come back and
/// `docCommentCloseFn` reads the closer.
pub fn verso_comment_body_fn(c: &ParserContext, s: &mut ParserState) {
    let open_pos = s.stx_stack.back().and_then(|top| top.get_pos(false));
    let Some(open_pos) = open_pos else {
        s.mk_error("internal error: expected the documentation comment's opening delimiter");
        return;
    };
    let start_pos = s.pos;
    finish_comment_block(true, 1, c, s);
    if s.has_error() {
        return;
    }
    let ini_sz = s.stack_size();
    let comment_end_pos = s.pos;
    let end_pos = prev(c, prev(c, comment_end_pos));
    let raw_end = BytePos::new(c.input.input_string().len());
    let end_pos = if end_pos <= raw_end { end_pos } else { raw_end };
    let inner_c = c.set_end_pos(end_pos);
    let block_ctxt = block_ctxt_for_doc_string(c.input.file_map(), open_pos, start_pos, end_pos);
    let ini_errs = std::mem::take(&mut s.recovered_errors);
    s.set_pos(start_pos);
    document_fn(&block_ctxt)(&inner_c, s);
    if s.error_msg.is_some() || !s.recovered_errors.is_empty() || !inner_c.input.at_end(s.pos) {
        s.restore(ini_sz, end_pos);
        let info = SourceInfo::Original {
            leading: Span::empty_at(start_pos),
            pos: start_pos,
            trailing: Span::empty_at(end_pos),
            end_pos,
        };
        let text = c.input.extract(start_pos, end_pos).to_owned();
        s.push_syntax(Syntax::atom(info, &text));
        s.mk_node(parse_failure_kind(), ini_sz);
    }
    if !fault(FAULT_VCB_KEEPS_DOC_ERRORS) {
        s.recovered_errors = ini_errs;
    }
    doc_comment_close_fn(c, s);
}

/// The function of the native `versoCommentBody` (`Term.lean:115-120`; its information is
/// `verso_comment_body_info` of the module `verso`): `node Lean.Parser.Command.versoCommentBody
/// versoCommentBodyFn`.
pub fn verso_comment_body() -> ParserFn {
    let kind = Name::dotted("Lean.Parser.Command.versoCommentBody");
    crate::engine::sequence::node_fn(kind, Arc::new(verso_comment_body_fn))
}
