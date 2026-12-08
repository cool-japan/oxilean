//! **Position checks** (`Lean/Parser/Basic.lean`, in Lean's order): `checkColEqFn`,
//! `checkColGeFn`, `checkColGtFn`, `checkLineEqFn` (rule E19).
//!
//! Without a saved position (`withPosition`) every check succeeds. Columns are Lean's:
//! `FileMap.toPosition`, in code points from the start of the line. The whitespace checks
//! (`checkWsBefore`, `checkNoWsBefore`, `checkLinebreakBefore`, `checkTailWs`) read the stack and
//! are with the token reader ([`crate::token::leaves`]).

use super::faults::{active, EngineFault};
use crate::filemap::Position;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::BytePos;
use std::sync::Arc;

/// The saved position and the current position as Lean's positions, or `None` without a saved
/// position.
fn positions(c: &ParserContext, s: &ParserState) -> Option<(Position, Position)> {
    let saved = c.cacheable.saved_pos?;
    let file_map = c.input.file_map();
    Some((file_map.to_position(saved), file_map.to_position(s.pos)))
}

/// The column of `pos` in bytes from the start of its line (only for the planted fault
/// [`EngineFault::ColGtCountsBytes`]).
fn byte_column(c: &ParserContext, pos: BytePos) -> usize {
    let file_map = c.input.file_map();
    let line = file_map.to_position(pos).line;
    pos.byte_idx()
        .saturating_sub(file_map.line_start(line).byte_idx())
}

/// `checkColEqFn errorMsg`: the current column equals the saved one.
pub fn check_col_eq_fn(error_msg: &str) -> ParserFn {
    let error_msg = error_msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if let Some((saved, pos)) = positions(c, s) {
            if pos.column != saved.column {
                s.mk_error(&error_msg);
            }
        }
    })
}

/// `checkColGeFn errorMsg`: the current column is at least the saved one.
pub fn check_col_ge_fn(error_msg: &str) -> ParserFn {
    let error_msg = error_msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if let Some((saved, pos)) = positions(c, s) {
            if pos.column < saved.column {
                s.mk_error(&error_msg);
            }
        }
    })
}

/// `checkColGtFn errorMsg`: the current column is greater than the saved one.
pub fn check_col_gt_fn(error_msg: &str) -> ParserFn {
    let error_msg = error_msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if let Some((saved, pos)) = positions(c, s) {
            let greater = if active(&EngineFault::ColGtCountsBytes) {
                let saved_pos = c.cacheable.saved_pos.unwrap_or_default();
                byte_column(c, s.pos) > byte_column(c, saved_pos)
            } else {
                pos.column > saved.column
            };
            if !greater {
                s.mk_error(&error_msg);
            }
        }
    })
}

/// `checkLineEqFn errorMsg`: the current position is on the line of the saved one.
pub fn check_line_eq_fn(error_msg: &str) -> ParserFn {
    let error_msg = error_msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if let Some((saved, pos)) = positions(c, s) {
            if pos.line != saved.line {
                s.mk_error(&error_msg);
            }
        }
    })
}
