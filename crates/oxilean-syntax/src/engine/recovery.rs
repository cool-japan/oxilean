//! **Error recovery** (`Lean/Parser/Basic.lean`, `Lean/Parser/Command.lean`): `RecoveryContext`,
//! `recoverFn` (`recover'`, `recover`), and the private `Command.skipUntil` (rule E17).

use crate::parser::{ParserContext, ParserFn, ParserState, RecoveredError};
use crate::syntax::BytePos;
use crate::token::basic::{take_until_fn, take_while_fn};
use crate::token::classes::is_whitespace;
use std::sync::Arc;

/// `RecoveryContext`: the state before the failing parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecoveryContext {
    /// `initialPos`: the position before the failing parser.
    pub initial_pos: BytePos,
    /// `initialSize`: the stack size before the failing parser.
    pub initial_size: usize,
}

/// A recovery handler (`RecoveryContext → Parser`, as functions).
pub type RecoveryHandler = Arc<dyn Fn(RecoveryContext) -> ParserFn + Send + Sync>;

/// A predicate on characters (`Char → Bool`).
pub type CharPredicate = Arc<dyn Fn(char) -> bool + Send + Sync>;

/// `recoverFn p recover`: `p`; when it fails, the handler runs on the failed state with the error
/// cleared. If the handler succeeds, its position and stack replace the failed ones, the error is
/// recorded in `recoveredErrors` (with the handler's position and stack) and the result is a
/// success; if it fails, the failure of `p` stands unchanged.
pub fn recover_fn(p: ParserFn, recover: RecoveryHandler) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        let ini_sz = s.stack_size();
        p(c, s);
        let Some(msg) = s.error_msg.clone() else {
            return;
        };
        let handler = recover(RecoveryContext {
            initial_pos: ini_pos,
            initial_size: ini_sz,
        });
        // Lean runs the handler on a copy (`{s with errorMsg := none}`) and keeps from it only
        // the position and the stack: the caches, `lhsPrec` and the recovered errors of the
        // handler's run are dropped, also on success.
        let mut s2 = s.clone();
        s2.error_msg = None;
        handler(c, &mut s2);
        if s.gap.is_none() {
            s.gap = s2.gap.take();
        }
        let before = s.lean_stderr.len().min(s2.lean_stderr.len());
        s.lean_stderr.extend(s2.lean_stderr.drain(before..));
        if s2.has_error() {
            return;
        }
        s.recovered_errors.push(RecoveredError {
            pos: s2.pos,
            stack: s2.stx_stack.clone(),
            error: msg,
        });
        s.pos = s2.pos;
        s.error_msg = None;
        s.stx_stack = s2.stx_stack;
    })
}

/// The private `Command.skipUntil pred`'s function: skips to the next character satisfying
/// `pred`, then over whitespace (`takeUntilFn pred >> takeWhileFn Char.isWhitespace`).
pub fn skip_until_fn(pred: CharPredicate) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        take_until_fn(|ch| pred(ch), c, s);
        if !s.has_error() {
            take_while_fn(is_whitespace, c, s);
        }
    })
}
