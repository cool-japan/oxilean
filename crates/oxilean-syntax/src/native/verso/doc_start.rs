//! **The docstring's base column, its start, and the beginning-of-line tests of the Verso
//! parser** (`Lean/DocString/Parser.lean:1450-1560`, `:1670-1678`; W10 step V1c of track
//! T-verso): `minContentIndent?`, `docStringBaseColumn`, `BlockCtxt.forDocString`,
//! `atDocStart`, `atBolAt`, `atBol`, `atBaseColumn`, `bol`, `bolThen` and `setStartLeading`,
//! each the port of the Lean function it names. Lines and columns come from the file map
//! ([`crate::filemap::FileMap::to_position`], Lean's numbers also for a position inside a
//! character or past the end of the text). Nothing here recurses with the input; the tree walk
//! of `setStartLeading` is the iterative [`Syntax::get_head_info_opt`] /
//! [`Syntax::set_head_info`] (decision N3.5 of the native design).

use super::contexts::BlockCtxt;
use super::helpers::{substring_all, FAMILY};
use crate::filemap::{FileMap, Position};
use crate::native::faults;
use crate::native::registry::NatArg;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::{BytePos, SourceInfo, Span, Syntax};
use std::sync::Arc;

/// Planted fault: [`at_doc_start`] requires a column strictly before `docStartPosition`'s.
pub const FAULT_AT_DOC_START_STRICT: &str = "at-doc-start-strict";
/// Planted fault: [`at_bol_at`] takes a tab before the position as a space.
pub const FAULT_AT_BOL_TAB_IS_SPACE: &str = "at-bol-tab-is-space";
/// Planted fault: [`bol_then`] keeps `p`'s error instead of replacing it by `description`.
pub const FAULT_BOL_THEN_KEEPS_P_ERROR: &str = "bol-then-keeps-p-error";
/// Planted fault: [`set_start_leading`] returns the syntax unchanged (gate G-ORC, the fault the
/// design names for Verso: "`setStartLeading` dropped").
pub const FAULT_SET_START_LEADING_DROPPED: &str = "set-start-leading-dropped";
/// Planted fault: [`min_content_indent`] counts the first line too.
pub const FAULT_MIN_CONTENT_FIRST_LINE: &str = "min-content-first-line";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// `String.posGE`: the first character boundary of `text` at or after `pos` (`pos` at most the
/// length of the text).
fn pos_ge(text: &str, pos: usize) -> usize {
    let mut p = pos;
    while p < text.len() && !text.is_char_boundary(p) {
        p += 1;
    }
    p
}

/// `minContentIndent? text startPos endPos` (`Parser.lean:1456-1476`): the least column of the
/// first non-space character of every non-empty line between `startPos` and `endPos`, the line
/// of `startPos` excluded (`afterNewline` is armed by a newline only); `None` without such a
/// line. The walk stops when the position after the character read passes `endPos` (rounded up
/// to a character boundary). Columns count code points; a tab or a lone CR is one column and a
/// non-space.
pub fn min_content_indent(text: &FileMap, start_pos: BytePos, end_pos: BytePos) -> Option<usize> {
    let src = text.source();
    let len = src.len();
    let mut result: Option<usize> = None;
    let mut this_line_col = 0usize;
    if end_pos.byte_idx() <= len {
        let end = pos_ge(src, end_pos.byte_idx());
        if start_pos.byte_idx() <= len {
            let mut i = pos_ge(src, start_pos.byte_idx());
            let mut after_newline = fault(FAULT_MIN_CONTENT_FIRST_LINE);
            while i != len {
                let Some(c) = src.get(i..).and_then(|t| t.chars().next()) else {
                    break;
                };
                i += c.len_utf8();
                if i > end {
                    break;
                }
                if c == '\n' {
                    after_newline = true;
                    this_line_col = 0;
                } else if after_newline && c != ' ' {
                    result = Some(match result {
                        Some(col) => col.min(this_line_col),
                        None => this_line_col,
                    });
                    after_newline = false;
                } else {
                    this_line_col += 1;
                }
            }
        }
    }
    result
}

/// `docStringBaseColumn text openPos startPos endPos` (`Parser.lean:1485-1493`): the least of
/// the opener's column, the closer's column (`endPos`, the `-` of `-/`) and
/// [`min_content_indent`].
pub fn doc_string_base_column(
    text: &FileMap,
    open_pos: BytePos,
    start_pos: BytePos,
    end_pos: BytePos,
) -> usize {
    let open_col = text.to_position(open_pos).column;
    let close_col = text.to_position(end_pos).column;
    let delim_col = open_col.min(close_col);
    match min_content_indent(text, start_pos, end_pos) {
        Some(content_col) => delim_col.min(content_col),
        None => delim_col,
    }
}

/// `BlockCtxt.forDocString text openPos startPos endPos` (`Parser.lean:1504-1521`): the base
/// column of [`doc_string_base_column`]; when the content starts past it, `docStartPosition` is
/// the position after the spaces at `startPos` (the end of the text when `startPos` is past
/// it); otherwise every other field keeps its default.
pub fn block_ctxt_for_doc_string(
    text: &FileMap,
    open_pos: BytePos,
    start_pos: BytePos,
    end_pos: BytePos,
) -> BlockCtxt {
    let base_column = doc_string_base_column(text, open_pos, start_pos, end_pos);
    let position = text.to_position(start_pos);
    if position.column <= base_column {
        return BlockCtxt {
            base_column: NatArg::from(base_column),
            ..BlockCtxt::default()
        };
    }
    let src = text.source();
    let pos = if start_pos.byte_idx() <= src.len() {
        let mut pos = pos_ge(src, start_pos.byte_idx());
        while pos != src.len() {
            if src.as_bytes().get(pos) == Some(&b' ') {
                pos += 1;
            } else {
                break;
            }
        }
        pos
    } else {
        src.len()
    };
    BlockCtxt {
        doc_start_position: text.to_position(BytePos::new(pos)),
        base_column: NatArg::from(base_column),
        ..BlockCtxt::default()
    }
}

/// `atDocStart ctxt c pos` (`Parser.lean:1527-1529`): `pos` is on `docStartPosition`'s line, at
/// or before its column.
pub fn at_doc_start(ctxt: &BlockCtxt, c: &ParserContext, pos: BytePos) -> bool {
    let position = c.input.file_map().to_position(pos);
    let start = ctxt.doc_start_position;
    let column_ok = if fault(FAULT_AT_DOC_START_STRICT) {
        position.column < start.column
    } else {
        position.column <= start.column
    };
    position.line == start.line && column_ok
}

/// `atBolAt ctxt c pos` (`Parser.lean:1535-1537`): only `' '` between the start of `pos`'s line
/// and `pos` (`Substring.Raw.all`, [`substring_all`]: a range that is no slice of the text, as
/// for `pos` inside a character or past the end, is `true` after Lean's `get!` panic), or
/// [`at_doc_start`]. The state only receives the panic line Lean prints.
pub fn at_bol_at(ctxt: &BlockCtxt, c: &ParserContext, s: &mut ParserState, pos: BytePos) -> bool {
    let file_map = c.input.file_map();
    let line_start = file_map.line_start(file_map.to_position(pos).line);
    let tab_is_space = fault(FAULT_AT_BOL_TAB_IS_SPACE);
    let span = Span {
        start: line_start,
        stop: pos,
    };
    substring_all(c, s, span, |ch| ch == ' ' || (tab_is_space && ch == '\t'))
        || at_doc_start(ctxt, c, pos)
}

/// `atBol ctxt c s` (`Parser.lean:1540-1541`): [`at_bol_at`] the state's position.
pub fn at_bol(ctxt: &BlockCtxt, c: &ParserContext, s: &mut ParserState) -> bool {
    let pos = s.pos;
    at_bol_at(ctxt, c, s, pos)
}

/// `atBaseColumn ctxt c pos` (`Parser.lean:1547-1548`): `pos`'s column is at most the base
/// column, or [`at_doc_start`].
pub fn at_base_column(ctxt: &BlockCtxt, c: &ParserContext, pos: BytePos) -> bool {
    c.input.file_map().to_position(pos).column <= ctxt.base_column.word()
        || at_doc_start(ctxt, c, pos)
}

/// `Lean.Position`'s `ToString`: `⟨line, column⟩`.
fn position_text(p: Position) -> String {
    format!("⟨{}, {}⟩", p.line, p.column)
}

/// `bol ctxt` (`Parser.lean:1550-1552`): at [`at_bol`] the state unchanged; otherwise fails
/// with `beginning of line at ⟨line, column⟩` at the current position.
pub fn bol(ctxt: &BlockCtxt) -> ParserFn {
    let ctxt = ctxt.clone();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if at_bol(&ctxt, c, s) {
            return;
        }
        let pos = s.pos;
        let msg = format!(
            "beginning of line at {}",
            position_text(c.input.file_map().to_position(pos))
        );
        s.mk_error_at(&msg, pos, None);
    })
}

/// `bolThen ctxt p description` (`Parser.lean:1554-1560`): at [`at_bol`] runs `p` and replaces
/// an error of `p` by `description` at `p`'s final position; otherwise fails with
/// `description` at the current position without running `p`.
pub fn bol_then(ctxt: &BlockCtxt, p: ParserFn, description: &str) -> ParserFn {
    let ctxt = ctxt.clone();
    let description = description.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if at_bol(&ctxt, c, s) {
            p(c, s);
            if s.has_error() && !fault(FAULT_BOL_THEN_KEEPS_P_ERROR) {
                let pos = s.pos;
                s.mk_error_at(&description, pos, None);
            }
        } else {
            let pos = s.pos;
            s.mk_error_at(&description, pos, None);
        }
    })
}

/// `setStartLeading startPos stx` (`Parser.lean:1670-1678`): when the head information of `stx`
/// (`getHeadInfo?`) is original, the head leaf gets it back with its leading substring starting
/// at `start_pos` (`setHeadInfo`); any other syntax is returned unchanged.
pub fn set_start_leading(start_pos: BytePos, stx: &Syntax) -> Syntax {
    if fault(FAULT_SET_START_LEADING_DROPPED) {
        return stx.clone();
    }
    match stx.get_head_info_opt() {
        Some(SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        }) => stx.set_head_info(SourceInfo::Original {
            leading: Span {
                start: start_pos,
                stop: leading.stop,
            },
            pos,
            trailing,
            end_pos,
        }),
        _ => stx.clone(),
    }
}
