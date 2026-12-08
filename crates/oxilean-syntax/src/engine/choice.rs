//! **Choice** (`Lean/Parser/Basic.lean`, in Lean's order): `mergeOrElseErrors`,
//! `OrElseOnAntiquotBehavior`, `orelseFnCore`, `orelseFn`, `atomicFn`, `lookaheadFn`,
//! `notFollowedByFn` (rules E9-E12, E16), and the antiquotation wrappers whose choice they are
//! (`tokenAntiquotFn`, `tokenWithAntiquot`, `withAntiquotFn`, `withAntiquotSuffixSpliceFn`).
//!
//! The antiquotation wrappers are ported here because `symbol`, `ident`, the literals and every
//! `nodeWithAntiquot` reach them on every call: their fast checks (`$`, `%`, an antiquotation
//! on the stack) decide whether the antiquotation side runs at all. What the antiquotation side
//! parses is the business of the antiquotation parsers of the grammar (`mkAntiquot`,
//! `mkAntiquotSplice`, `def` records); the quotation gates are phase 3c.

use super::faults::{active, EngineFault};
use super::sequence::andthen_fn;
use super::tokens::symbol_no_antiquot_fn;
use super::toolchain::{toolchain_fn, ToolchainApp, ANTIQUOT_EXPR};
use crate::name::Name;
use crate::parser::{ParserContext, ParserError, ParserFn, ParserState};
use crate::syntax::{kinds, BytePos, SyntaxNodeKind};
use crate::token::leaves::check_no_ws_before_fn;
use std::sync::Arc;

/// `mergeOrElseErrors s error1 iniPos mergeErrors`: if `s` failed at `ini_pos`, its error
/// becomes `error1` merged with it (when `merge_errors`); otherwise nothing changes.
pub fn merge_or_else_errors(
    s: &mut ParserState,
    error1: &ParserError,
    ini_pos: BytePos,
    merge_errors: bool,
) {
    if s.pos != ini_pos {
        return;
    }
    if let Some(error2) = s.error_msg.take() {
        s.error_msg = Some(if merge_errors {
            error1.merge(&error2)
        } else {
            error2
        });
    }
}

/// `OrElseOnAntiquotBehavior`: what `p <|> q` does when `p` parsed exactly one antiquotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrElseOnAntiquotBehavior {
    /// `acceptLhs`: return it.
    AcceptLhs,
    /// `takeLongest`: return the result of `q` instead if it made more progress.
    TakeLongest,
    /// `merge`: like `takeLongest`, and a choice node if both made the same progress.
    Merge,
}

/// `orelseFnCore p q antiquotBehavior` (rule E9): `p`; if it failed **without consuming**, `q`
/// from the start with the two errors merged when `q` fails at the start too. A failure of `p`
/// after consuming input is final. When `p` succeeded with exactly one antiquotation, `q` is
/// tried as well and the behaviour decides.
pub fn orelse_fn_core(p: ParserFn, q: ParserFn, behavior: OrElseOnAntiquotBehavior) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        let ini_pos = s.pos;
        p(c, s);
        if let Some(error_msg) = s.error_msg.clone() {
            if s.pos == ini_pos {
                if active(&EngineFault::OrelseKeepsError) {
                    s.shrink_stack(ini_sz);
                    s.pos = ini_pos;
                } else {
                    s.restore(ini_sz, ini_pos);
                }
                q(c, s);
                merge_or_else_errors(s, &error_msg, ini_pos, true);
            }
            return;
        }
        // `let pBack := s.stxStack.back` (Lean/Parser/Basic.lean:237) is used only behind the
        // short-circuit `||` of :238, and the compiled Lean reads it only there: after a success
        // that leaves the stack empty (`skipRestOfLine` at the end of the input, Verso) real
        // Lean prints no `SyntaxStack.back` panic. So the top is read after the two tests
        // (the merge of the native family `verso`; cases AV1b v1b-srl-eoi*, AV3a av3a-nel-srl-*,
        // AV4 av4-sud-*).
        if behavior == OrElseOnAntiquotBehavior::AcceptLhs || s.stack_size() != ini_sz + 1 {
            return;
        }
        let p_back = s.stack_back();
        if !p_back.is_antiquots() {
            return;
        }
        let p_pos = s.pos;
        s.restore(ini_sz, ini_pos);
        q(c, s);
        if s.has_error() {
            s.restore(ini_sz, p_pos);
            s.push_syntax(p_back);
            return;
        }
        if s.pos > p_pos {
            return;
        }
        let q_is_antiquots = s.stx_stack.back().is_some_and(|stx| stx.is_antiquots());
        if s.pos < p_pos
            || behavior != OrElseOnAntiquotBehavior::Merge
            || s.stack_size() != ini_sz + 1
            || !q_is_antiquots
        {
            s.restore(ini_sz, p_pos);
            s.push_syntax(p_back);
            return;
        }
        let q_back = s.stx_stack.back().cloned().unwrap_or_default();
        s.pop_syntax();
        for stx in [p_back, q_back] {
            if stx.is_of_kind(kinds::choice()) {
                s.stx_stack.extend(stx.get_args().iter().cloned());
            } else {
                s.push_syntax(stx);
            }
        }
        s.mk_node(kinds::choice().clone(), ini_sz);
    })
}

/// `orelseFn p q` (`orelseFnCore` with `merge`).
pub fn orelse_fn(p: ParserFn, q: ParserFn) -> ParserFn {
    orelse_fn_core(p, q, OrElseOnAntiquotBehavior::Merge)
}

/// `atomicFn p`: on failure the position goes back to the start (the stack and the error stay).
pub fn atomic_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_pos = s.pos;
        p(c, s);
        if s.has_error() {
            s.pos = ini_pos;
        }
    })
}

/// `lookaheadFn p`: `p`, then back to the start on success (on failure the failed state stays).
pub fn lookahead_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        let ini_pos = s.pos;
        p(c, s);
        if !s.has_error() {
            s.restore(ini_sz, ini_pos);
        }
    })
}

/// `notFollowedByFn p msg`: succeeds (nothing pushed) iff `p` fails; otherwise fails with
/// "unexpected {msg}".
pub fn not_followed_by_fn(p: ParserFn, msg: &str) -> ParserFn {
    let text = format!("unexpected {msg}");
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        let ini_pos = s.pos;
        p(c, s);
        if s.has_error() {
            s.restore(ini_sz, ini_pos);
        } else {
            s.restore(ini_sz, ini_pos);
            s.mk_unexpected_error(&text, Vec::new(), true);
        }
    })
}

/// `tokenAntiquotFn` (`Lean/Parser/Basic.lean:1816`): after a token, `%$x` (no space on either
/// side) makes the token an antiquotation `token_antiquot`; any failure restores the state.
///
/// The antiquotation's expression is Lean's `antiquotExpr` (Basic.lean:1814, with
/// `antiquotNestedExpr` and its `decQuotDepth`, Basic.lean:1813): a `def` record of the
/// toolchain grammar, taken from the environment of the run ([`toolchain_fn`] of
/// [`ANTIQUOT_EXPR`]; the named gap `Lean.Parser.antiquotExpr` in an environment without the
/// toolchain's records), not composed here.
pub fn token_antiquot_fn() -> ParserFn {
    let body = andthen_fn(
        check_no_ws_before_fn("no space before"),
        andthen_fn(
            symbol_no_antiquot_fn("%"),
            andthen_fn(
                symbol_no_antiquot_fn("$"),
                andthen_fn(
                    check_no_ws_before_fn("no space before"),
                    toolchain_fn(ToolchainApp::constant(ANTIQUOT_EXPR)),
                ),
            ),
        ),
    );
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if s.has_error() {
            return;
        }
        let ini_sz = s.stack_size();
        let ini_pos = s.pos;
        body(c, s);
        if s.has_error() {
            s.restore(ini_sz, ini_pos);
            return;
        }
        s.mk_node(Name::mk_simple("token_antiquot"), ini_sz.saturating_sub(1));
    })
}

/// The function of `tokenWithAntiquot p`: `p`, then [`token_antiquot_fn`] when the next
/// character is `%`.
pub fn token_with_antiquot_fn(p: ParserFn) -> ParserFn {
    let antiquot = token_antiquot_fn();
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(c, s);
        if c.input.get(s.pos) == '%' {
            antiquot(c, s);
        }
    })
}

/// `withAntiquotFn antiquotP p antiquotBehavior`: at a `$`, `antiquotP <|> p` with the given
/// behaviour; otherwise `p` alone.
pub fn with_antiquot_fn(
    antiquot_p: ParserFn,
    p: ParserFn,
    behavior: OrElseOnAntiquotBehavior,
) -> ParserFn {
    let both = orelse_fn_core(antiquot_p, p.clone(), behavior);
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if c.input.get(s.pos) == '$'
            && !(active(&EngineFault::AntiquotRefusedAtDepthZero) && c.cacheable.quot_depth == 0)
        {
            both(c, s);
        } else {
            p(c, s);
        }
    })
}

/// The function of `withAntiquotSuffixSplice kind p suffix`: `p`; when it gave an antiquotation,
/// `suffix` too, both put into a node `kind.antiquot_suffix_splice` (a failing `suffix` is
/// undone).
pub fn with_antiquot_suffix_splice_fn(
    kind: SyntaxNodeKind,
    p: ParserFn,
    suffix: ParserFn,
) -> ParserFn {
    let splice_kind = kind.append(&Name::mk_simple("antiquot_suffix_splice"));
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        p(c, s);
        // `!s.hasError && s.stxStack.back.isAntiquots`: the top is read (and Lean panics on an
        // empty stack) only after a success.
        if s.has_error() || !s.stack_back().is_antiquots() {
            return;
        }
        let ini_sz = s.stack_size();
        let ini_pos = s.pos;
        suffix(c, s);
        if s.has_error() {
            s.restore(ini_sz, ini_pos);
            return;
        }
        if active(&EngineFault::SuffixSpliceNoWrap) {
            return;
        }
        let size = s.stack_size();
        s.mk_node(splice_kind.clone(), size.saturating_sub(2));
    })
}
