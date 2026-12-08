//! **Columns, saved positions and the stack size of the Verso parser**
//! (`Lean/DocString/Parser.lean:396-461`, `:816-817` for `withCurrentStackSize`; W10 step V1b
//! of track T-verso). Each function is the port of the Lean function it names.
//!
//! Lean's functions that take a function parameter (`withCurrentColumn`, `withStartPos`,
//! `withCurrentStackSize`) are combinators over a Rust closure; no oracle case can name them (the
//! case language has no lambda), their callers in this family reach them.

use super::helpers::{atomic_fn_prime, with_trailing, FAMILY};
use crate::engine::sequence::andthen_fn;
use crate::native::faults;
use crate::native::registry::NatArg;
use crate::parser::{adapt_cacheable_context_fn, CacheableParserContext};
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::BytePos;
use std::sync::Arc;

/// Planted fault: [`current_column`] counts bytes from the start of the line instead of code
/// points.
pub const FAULT_COLUMN_BYTES: &str = "column-bytes";
/// Planted fault: [`check_indent_ge`] requires a column greater than the saved one.
pub const FAULT_CHECK_INDENT_GE_STRICT: &str = "check-indent-ge-strict";
/// Planted fault: [`after_marker`] saves the position after the marker's whitespace instead of
/// right after the marker.
pub const FAULT_AFTER_MARKER_SAVES_AFTER_WS: &str = "after-marker-saves-after-ws";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// `Lean.Parser.ParserContext.currentColumn` (`Parser.lean:396-398`): the column of `s.pos` by
/// the file map (code points from the start of the line; Lean's numbers for a position inside a
/// character or past the end of the text, [`crate::filemap::FileMap::to_position`]).
pub fn current_column(c: &ParserContext, s: &ParserState) -> usize {
    let file_map = c.input.file_map();
    if fault(FAULT_COLUMN_BYTES) {
        let line = file_map.to_position(s.pos).line;
        return s
            .pos
            .byte_idx()
            .saturating_sub(file_map.line_start(line).byte_idx());
    }
    file_map.to_position(s.pos).column
}

/// `withCurrentColumn p` (`Parser.lean:400-401`): `p` applied to the current column.
pub fn with_current_column(p: impl Fn(usize) -> ParserFn + Send + Sync + 'static) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let col = current_column(c, s);
        p(col)(c, s)
    })
}

/// `withPositionAt pos p` (`Parser.lean:407-408`): `p` with `pos` as the saved position
/// (`adaptCacheableContextFn`, so the outer saved position is back afterwards).
pub fn with_position_at(pos: BytePos, p: ParserFn) -> ParserFn {
    adapt_cacheable_context_fn(
        move |ctx: &CacheableParserContext| CacheableParserContext {
            saved_pos: Some(pos),
            ..ctx.clone()
        },
        p,
    )
}

/// `withPositionHere p` (`Parser.lean:411`): [`with_position_at`] the current position.
pub fn with_position_here(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| with_position_at(s.pos, p.clone())(c, s))
}

/// `afterMarker marker ws contents` (`Parser.lean:422-423`): `atomicFn' marker >>
/// withPositionHere (withTrailing ws >> contents)`: the position saved for `contents` is the one
/// right after the marker, before its whitespace, and `ws` runs under it too.
pub fn after_marker(marker: ParserFn, ws: ParserFn, contents: ParserFn) -> ParserFn {
    let marker = atomic_fn_prime(marker);
    let trailing = with_trailing(ws);
    let rest = with_position_here(andthen_fn(trailing.clone(), contents.clone()));
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        marker(c, s);
        if s.has_error() {
            return;
        }
        if !fault(FAULT_AFTER_MARKER_SAVES_AFTER_WS) {
            rest(c, s);
            return;
        }
        // The planted fault: the whitespace outside, the position saved after it.
        trailing(c, s);
        if !s.has_error() {
            with_position_here(contents.clone())(c, s);
        }
    })
}

/// `withNoPosition p` (`Parser.lean:429-430`): `p` with no saved position.
pub fn with_no_position(p: ParserFn) -> ParserFn {
    adapt_cacheable_context_fn(
        |ctx: &CacheableParserContext| CacheableParserContext {
            saved_pos: None,
            ..ctx.clone()
        },
        p,
    )
}

/// `checkIndent col` (`Parser.lean:433-434`): fails with `indentation at {col}` (at the current
/// position) unless the current column is at least `col`. `col` is Lean's `Nat`: beyond the
/// machine word no column reaches it, and the message prints its exact value ([`NatArg`]).
pub fn check_indent(col: NatArg) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if current_column(c, s) < col.word() || col.is_beyond_word() {
            let pos = s.pos;
            s.mk_error_at(&format!("indentation at {col}"), pos, None);
        }
    })
}

/// The column of the saved position, or `None` without one (`Parser.lean:441-443`, `:453-455`).
fn saved_column(c: &ParserContext) -> Option<usize> {
    let saved = c.cacheable.saved_pos?;
    Some(c.input.file_map().to_position(saved).column)
}

/// `checkIndentGe what` (`Parser.lean:440-445`): without a saved position nothing; otherwise
/// fails with `{what} with indentation at least {col}` unless the current column is at least the
/// saved position's column `col`.
pub fn check_indent_ge(what: &str) -> ParserFn {
    let what = what.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if let Some(col) = saved_column(c) {
            let cur = current_column(c, s);
            let ok = if fault(FAULT_CHECK_INDENT_GE_STRICT) {
                cur > col
            } else {
                cur >= col
            };
            if !ok {
                s.mk_error(&format!("{what} with indentation at least {col}"));
            }
        }
    })
}

/// `checkIndentEq what` (`Parser.lean:452-457`): without a saved position nothing; otherwise
/// fails with `{what} at column {col}` unless the current column is the saved one.
pub fn check_indent_eq(what: &str) -> ParserFn {
    let what = what.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if let Some(col) = saved_column(c) {
            if current_column(c, s) != col {
                s.mk_error(&format!("{what} at column {col}"));
            }
        }
    })
}

/// `withStartPos p` (`Parser.lean:461`): `p` applied to the position where it starts.
pub fn with_start_pos(p: impl Fn(BytePos) -> ParserFn + Send + Sync + 'static) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let pos = s.pos;
        p(pos)(c, s)
    })
}

/// `withCurrentStackSize p` (`Parser.lean:816-817`): `p` applied to the size of the stack.
pub fn with_current_stack_size(p: impl Fn(usize) -> ParserFn + Send + Sync + 'static) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let size = s.stx_stack.size();
        p(size)(c, s)
    })
}
