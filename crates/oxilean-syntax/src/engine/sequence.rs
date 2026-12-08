//! **Sequencing, nodes and precedence checks** (`Lean/Parser/Basic.lean`, in Lean's order):
//! `checkStackTopFn`, `andthenFn`, `nodeFn`, `trailingNodeFn`, `errorFn`, `errorAtSavedPosFn`,
//! `checkPrecFn`, `checkLhsPrecFn`, `setLhsPrecFn`, `withResultOfFn` (rules E6-E8, E21, E36,
//! E37, E43, E46).
//!
//! `leadingNode`, `trailingNode`, `group`, `many1Unbox`, `patternIgnore` and
//! `Term.structInstFields` are `def` records of the grammar built from these primitives; they
//! have no code here (the compiler evaluates their trees).

use super::faults::{active, EngineFault};
use crate::parser::{ParserContext, ParserFn, ParserState, Prec};
use crate::syntax::{Syntax, SyntaxNodeKind};
use std::sync::Arc;

/// A function `Syntax → Bool` (the argument of `checkStackTop`).
pub type SyntaxPredicate = Arc<dyn Fn(&Syntax) -> bool + Send + Sync>;

/// A function `Syntax → Syntax` (the argument of `withResultOf`).
pub type SyntaxMap = Arc<dyn Fn(&Syntax) -> Syntax + Send + Sync>;

/// The message of `checkPrec` and `checkLhsPrec`.
pub const PREC_ERROR: &str =
    "unexpected token at this precedence level; consider parenthesizing the term";

/// `checkStackTopFn p msg`: fails with `msg` (unexpected, `missing` pushed) unless `p` holds for
/// the top of the stack (`missing` when the stack is empty).
pub fn check_stack_top_fn(p: SyntaxPredicate, msg: &str) -> ParserFn {
    let msg = msg.to_owned();
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        let top = s.stack_back();
        if !p(&top) {
            s.mk_unexpected_error(&msg, Vec::new(), true);
        }
    })
}

/// `andthenFn p q`: `p`, then `q` unless `p` failed.
pub fn andthen_fn(p: ParserFn, q: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(c, s);
        if !s.has_error() {
            q(c, s);
        }
    })
}

/// `nodeFn n p`: `p`, then everything it pushed wrapped into a node of kind `n`, **also when
/// `p` failed** (`mkNode` pushes `missing` instead when `p` failed without pushing anything).
pub fn node_fn(n: SyntaxNodeKind, p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        p(c, s);
        if active(&EngineFault::NodeNoWrapOnFailure) && s.has_error() {
            return;
        }
        s.mk_node(n.clone(), ini_sz);
    })
}

/// `trailingNodeFn n p`: like [`node_fn`], the node also taking the element below (the
/// left-hand side).
pub fn trailing_node_fn(n: SyntaxNodeKind, p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        p(c, s);
        s.mk_trailing_node(n.clone(), ini_sz);
    })
}

/// `errorFn msg`: fails with the unexpected message `msg`.
pub fn error_fn(msg: &str) -> ParserFn {
    let msg = msg.to_owned();
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        s.mk_unexpected_error(&msg, Vec::new(), true);
    })
}

/// `errorAtSavedPosFn msg delta`: without a saved position nothing happens; otherwise fails with
/// `msg` at the saved position (one character further when `delta`).
pub fn error_at_saved_pos_fn(msg: &str, delta: bool) -> ParserFn {
    let msg = msg.to_owned();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if let Some(pos) = c.cacheable.saved_pos {
            let pos = if delta { c.input.next(pos) } else { pos };
            s.mk_unexpected_error_at(&msg, pos);
        }
    })
}

/// `checkPrecFn prec`: succeeds if the precedence of the context is at most `prec`.
pub fn check_prec_fn(prec: Prec) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if c.cacheable.prec > prec {
            s.mk_unexpected_error(PREC_ERROR, Vec::new(), true);
        }
    })
}

/// `checkLhsPrecFn prec`: succeeds if `s.lhsPrec ≥ prec`.
pub fn check_lhs_prec_fn(prec: Prec) -> ParserFn {
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        if s.lhs_prec < prec {
            s.mk_unexpected_error(PREC_ERROR, Vec::new(), true);
        }
    })
}

/// `setLhsPrecFn prec`: sets `lhsPrec` unless there is an error.
pub fn set_lhs_prec_fn(prec: Prec) -> ParserFn {
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        if !s.has_error() {
            s.lhs_prec = prec;
        }
    })
}

/// `withResultOfFn p f`: `p`, then its top replaced by `f` of it (not on failure).
pub fn with_result_of_fn(p: ParserFn, f: SyntaxMap) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(c, s);
        if s.has_error() {
            return;
        }
        let stx = s.stack_back();
        s.pop_syntax();
        s.push_syntax(f(&stx));
    })
}

/// The function of `many1Unbox` (`Lean.Parser.many1Unbox#0` of the dump): a node with exactly
/// one argument is replaced by that argument.
pub fn many1_unbox(stx: &Syntax) -> Syntax {
    if stx.get_num_args() == 1 {
        stx.get_arg(0).clone()
    } else {
        stx.clone()
    }
}
