//! **The recovery helpers of the Verso parser** (W10 step V3a of track T-verso):
//! `Lean/DocString/Parser.lean:838-933`, each function the port of the Lean declaration it
//! names (`recoverPendingError`, `recoverAtErrPos`, `recoverBlockAtErrPos`, `recoverWsAtErrPos`,
//! `recoverNonSpaceAtErrPos`, `recoverEol`, `recoverEolAtErrPos`, `recoverLineAtErrPos`,
//! `closeRefNameWith`, `closeRefName`, `recoverArgAtErrPos`, `recoverEolWithAtErrPos`,
//! `recoverSkip`, `recoverHereWith`).
//!
//! Lean runs a recovery parser on a copy of the failed state (`{ s with errorMsg := none }`) and
//! keeps from it what each function names. The fields of [`ParserState`] that are not Lean's
//! (`gap`, `lean_stderr`) are carried from the copy as [`crate::engine::recovery::recover_fn`]
//! carries them, so a named gap reached during a recovery is never lost.

use super::helpers::{ignore_fn, skip_fn, FAMILY};
use super::lines::{skip_block, skip_rest_of_line, skip_to_newline};
use super::markers::str_fn;
use super::position::with_current_stack_size;
use crate::engine::recovery::{recover_fn, RecoveryContext};
use crate::engine::sequence::andthen_fn;
use crate::native::faults;
use crate::parser::{ParserContext, ParserFn, ParserState, RecoveredError};
use crate::syntax::Syntax;
use crate::token::basic::take_until_fn;
use std::sync::Arc;

/// Planted fault: [`recover_pending_error`] records the error where the recovery stopped
/// instead of where it occurred.
pub const FAULT_RECOVER_AT_RECOVERY_POS: &str = "recover-at-recovery-pos";
/// Planted fault: [`close_ref_name_with`] treats a newline as a character that cuts a name
/// short.
pub const FAULT_CLOSE_REF_NEWLINE_CUTS: &str = "close-ref-newline-cuts";
/// Planted fault: [`recover_non_space_at_err_pos`] keeps what `p` pushed.
pub const FAULT_NON_SPACE_KEEPS_STACK: &str = "non-space-keeps-stack";
/// Planted fault: [`recover_here_with`] keeps the position where `p` stopped.
pub const FAULT_HERE_WITH_KEEPS_POS: &str = "here-with-keeps-pos";

fn fault(id: &'static str) -> bool {
    faults::active(FAMILY, id)
}

/// The fields of [`ParserState`] that are not Lean's, carried from the copy `from` that a
/// recovery ran on into `to` (as [`recover_fn`] does): the first named gap, and the standard
/// error lines the copy added.
fn carry_side_fields(to: &mut ParserState, from: &mut ParserState) {
    if to.gap.is_none() {
        to.gap = from.gap.take();
    }
    let before = to.lean_stderr.len().min(from.lean_stderr.len());
    to.lean_stderr.extend(from.lean_stderr.drain(before..));
}

/// `recoverPendingError recover` (`Parser.lean:842-853`): when the state has an error, runs
/// `recover` on it without the error; when `recover` succeeds, its position and stack replace
/// the failed ones and the error is recorded at the position where it occurred (with the
/// recovered stack); when `recover` fails, the failed state stands. Without an error, nothing.
pub fn recover_pending_error(recover: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        recover_pending_error_run(&recover, c, s);
    })
}

/// The body of [`recover_pending_error`].
fn recover_pending_error_run(recover: &ParserFn, c: &ParserContext, s: &mut ParserState) {
    let Some(msg) = s.error_msg.clone() else {
        return;
    };
    let err_pos = s.pos;
    let mut s2 = s.clone();
    s2.error_msg = None;
    recover(c, &mut s2);
    carry_side_fields(s, &mut s2);
    if s2.has_error() {
        return;
    }
    let pos = if fault(FAULT_RECOVER_AT_RECOVERY_POS) {
        s2.pos
    } else {
        err_pos
    };
    s.pos = s2.pos;
    s.error_msg = None;
    s.stx_stack = s2.stx_stack;
    s.recovered_errors.push(RecoveredError {
        pos,
        stack: s.stx_stack.clone(),
        error: msg,
    });
}

/// `recoverAtErrPos p recover` (`Parser.lean:855-861`): `recoverPendingError recover c (p c s)`.
pub fn recover_at_err_pos(p: ParserFn, recover: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(c, s);
        recover_pending_error_run(&recover, c, s);
    })
}

/// `recoverBlockAtErrPos p` (`Parser.lean:863-864`): `recoverAtErrPos p (ignoreFn skipBlock)`.
pub fn recover_block_at_err_pos(p: ParserFn) -> ParserFn {
    recover_at_err_pos(p, ignore_fn(skip_block()))
}

/// `recoverWsAtErrPos p` (`Parser.lean:866-868`): `recoverAtErrPos p (ignoreFn <| takeUntilFn
/// (fun c => c == ' ' || c == '\n'))`.
pub fn recover_ws_at_err_pos(p: ParserFn) -> ParserFn {
    let skip: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        take_until_fn(|ch| ch == ' ' || ch == '\n', c, s);
    });
    recover_at_err_pos(p, ignore_fn(skip))
}

/// `recoverNonSpaceAtErrPos p` (`Parser.lean:870-874`): `withCurrentStackSize fun iniSz =>
/// recoverAtErrPos p (ignoreFn (takeUntilFn (fun c => c != ' ')) >> fun _ s => s.shrinkStack
/// iniSz)`.
pub fn recover_non_space_at_err_pos(p: ParserFn) -> ParserFn {
    with_current_stack_size(move |ini_sz| {
        let skip: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
            take_until_fn(|ch| ch != ' ', c, s);
        });
        let shrink: ParserFn = Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
            if !fault(FAULT_NON_SPACE_KEEPS_STACK) {
                s.shrink_stack(ini_sz);
            }
        });
        recover_at_err_pos(p.clone(), andthen_fn(ignore_fn(skip), shrink))
    })
}

/// `recoverEol p` (`Parser.lean:876-877`): `recoverFn p fun _ => ignoreFn <| skipToNewline`
/// (the error recorded where the skip stopped, by `recoverFn`).
pub fn recover_eol(p: ParserFn) -> ParserFn {
    let skip = ignore_fn(Arc::new(skip_to_newline));
    recover_fn(p, Arc::new(move |_rctx: RecoveryContext| skip.clone()))
}

/// `recoverEolAtErrPos p` (`Parser.lean:879-880`): `recoverAtErrPos p (ignoreFn
/// skipToNewline)`.
pub fn recover_eol_at_err_pos(p: ParserFn) -> ParserFn {
    recover_at_err_pos(p, ignore_fn(Arc::new(skip_to_newline)))
}

/// `recoverLineAtErrPos p` (`Parser.lean:882-883`): `recoverAtErrPos p (ignoreFn
/// skipRestOfLine)`.
pub fn recover_line_at_err_pos(p: ParserFn) -> ParserFn {
    recover_at_err_pos(p, ignore_fn(skip_rest_of_line()))
}

/// `closeRefNameWith closer` (`Parser.lean:885-897`): at a character other than `]` and a
/// newline (not at the end of the input) the error "a character other than '^', '[', '\\', or
/// a tab" without moving; otherwise `strFn closer`.
pub fn close_ref_name_with(closer: &str) -> ParserFn {
    let close = str_fn(closer);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let cut_short = if c.input.at_end(s.pos) {
            false
        } else {
            let ch = c.input.get(s.pos);
            let newline_ends = !fault(FAULT_CLOSE_REF_NEWLINE_CUTS);
            !(ch == ']' || (ch == '\n' && newline_ends))
        };
        if cut_short {
            s.mk_error("a character other than '^', '[', '\\', or a tab");
        } else {
            close(c, s);
        }
    })
}

/// `closeRefName` (`Parser.lean:899-900`): `closeRefNameWith "]"`.
pub fn close_ref_name() -> ParserFn {
    close_ref_name_with("]")
}

/// `recoverArgAtErrPos closes p` (`Parser.lean:902-907`): `recoverAtErrPos p (ignoreFn <|
/// takeUntilFn (fun c => c == ' ' || c == '\n' || closes c))`.
pub fn recover_arg_at_err_pos(
    closes: impl Fn(char) -> bool + Send + Sync + 'static,
    p: ParserFn,
) -> ParserFn {
    let skip: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        take_until_fn(|ch| ch == ' ' || ch == '\n' || closes(ch), c, s);
    });
    recover_at_err_pos(p, ignore_fn(skip))
}

/// `recoverEolWithAtErrPos stxs p` (`Parser.lean:909-924`): `p`; on failure skips to the end of
/// the line on the state without the error and, when that succeeds, replaces everything `p`
/// pushed with `stxs` and records the error where `p` stopped (the result is the skipping
/// state, with the recovered errors of the failed one plus the new one); when the skip fails,
/// the failed state stands.
pub fn recover_eol_with_at_err_pos(stxs: Vec<Syntax>, p: ParserFn) -> ParserFn {
    let skip = ignore_fn(Arc::new(skip_to_newline));
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        p(c, s);
        let Some(msg) = s.error_msg.clone() else {
            return;
        };
        let err_pos = s.pos;
        let mut s2 = s.clone();
        s2.error_msg = None;
        skip(c, &mut s2);
        if s2.has_error() {
            carry_side_fields(s, &mut s2);
            return;
        }
        s2.shrink_stack(ini_sz);
        for stx in &stxs {
            s2.push_syntax(stx.clone());
        }
        let mut recovered = s.recovered_errors.clone();
        recovered.push(RecoveredError {
            pos: err_pos,
            stack: s2.stx_stack.clone(),
            error: msg,
        });
        s2.recovered_errors = recovered;
        *s = s2;
    })
}

/// `recoverSkip p` (`Parser.lean:926-927`): `recoverFn p fun _ => skipFn`.
pub fn recover_skip(p: ParserFn) -> ParserFn {
    recover_fn(
        p,
        Arc::new(|_rctx: RecoveryContext| -> ParserFn { Arc::new(skip_fn) }),
    )
}

/// `recoverHereWith stxs p` (`Parser.lean:929-933`): `recoverFn p fun rctx => fun _ s =>
/// stxs.foldl (init := s.restore rctx.initialSize rctx.initialPos) (·.pushSyntax ·)`.
pub fn recover_here_with(stxs: Vec<Syntax>, p: ParserFn) -> ParserFn {
    let stxs = Arc::new(stxs);
    recover_fn(
        p,
        Arc::new(move |rctx: RecoveryContext| -> ParserFn {
            let stxs = Arc::clone(&stxs);
            Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
                let pos = if fault(FAULT_HERE_WITH_KEEPS_POS) {
                    s.pos
                } else {
                    rctx.initial_pos
                };
                s.restore(rctx.initial_size, pos);
                for stx in stxs.iter() {
                    s.push_syntax(stx.clone());
                }
            })
        }),
    )
}
