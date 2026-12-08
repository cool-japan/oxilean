//! **Repetition** (`Lean/Parser/Basic.lean`, in Lean's order): `optionalFn`, `manyAux`,
//! `manyFn`, `many1Fn`, `sepByFnAux`, `sepByFn`, `sepBy1Fn`, and the two constant parsers
//! `pushNone` and `skip` (rules E13-E15, E17).
//!
//! Lean writes `manyAux` and `sepByFnAux` as (tail-)recursive functions; they are loops here,
//! with the same states at the same points.

use super::faults::{active, EngineFault};
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::{kinds, Syntax};
use std::sync::Arc;

/// The message of `many` when an iteration consumed nothing.
pub const MANY_NO_PROGRESS: &str =
    "invalid 'many' parser combinator application, parser did not consume anything";

fn null_kind() -> crate::syntax::SyntaxNodeKind {
    kinds::null().clone()
}

/// `optionalFn p`: `p`; a failure without consuming is undone; in every case the result is
/// wrapped into a null node (so a failure after consuming stays a failure, inside the node).
pub fn optional_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        let ini_pos = s.pos;
        p(c, s);
        if s.has_error() && s.pos == ini_pos {
            s.restore(ini_sz, ini_pos);
        }
        s.mk_node(null_kind(), ini_sz);
    })
}

/// `manyAux p`: `p` until it fails; a failure without consuming ends the loop successfully (the
/// failed iteration undone), a failure after consuming is the result. An iteration that
/// succeeds without consuming is an error. An iteration that pushed more than one element is
/// wrapped into a null node.
pub fn many_aux(p: &ParserFn, c: &ParserContext, s: &mut ParserState) {
    loop {
        let ini_sz = s.stack_size();
        let ini_pos = s.pos;
        p(c, s);
        if s.has_error() {
            if ini_pos == s.pos {
                s.restore(ini_sz, ini_pos);
            }
            return;
        }
        if ini_pos == s.pos {
            if active(&EngineFault::ManyAcceptsNoProgress) {
                return;
            }
            s.mk_unexpected_error(MANY_NO_PROGRESS, Vec::new(), true);
            return;
        }
        if s.stack_size() > ini_sz + 1 {
            s.mk_node(null_kind(), ini_sz);
        }
    }
}

/// `manyFn p`: [`many_aux`], everything wrapped into a null node.
pub fn many_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        many_aux(&p, c, s);
        s.mk_node(null_kind(), ini_sz);
    })
}

/// `many1Fn p`: `p >> manyAux p`, wrapped into a null node.
pub fn many1_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        p(c, s);
        if !s.has_error() {
            many_aux(&p, c, s);
        }
        s.mk_node(null_kind(), ini_sz);
    })
}

/// `sepByFnAux p sep allowTrailingSep iniSz pOpt`: elements and separators alternately, all in
/// one null node from `ini_sz`. `p_opt` says whether the next element may be absent: at the
/// start it is `true` for `sepBy` and `false` for `sepBy1`; after a separator it is
/// `allow_trailing_sep`. A missing required element is a `missing` (with the error); a failing
/// separator ends the list successfully.
pub fn sep_by_fn_aux(
    p: &ParserFn,
    sep: &ParserFn,
    allow_trailing_sep: bool,
    ini_sz: usize,
    p_opt: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let mut p_opt = p_opt;
    loop {
        let sz = s.stack_size();
        let pos = s.pos;
        p(c, s);
        if s.has_error() {
            if s.pos > pos {
                s.mk_node(null_kind(), ini_sz);
            } else if p_opt {
                s.restore(sz, pos);
                s.mk_node(null_kind(), ini_sz);
            } else {
                s.push_syntax(Syntax::Missing);
                s.mk_node(null_kind(), ini_sz);
            }
            return;
        }
        if s.stack_size() > sz + 1 {
            s.mk_node(null_kind(), sz);
        }
        let sz = s.stack_size();
        let pos = s.pos;
        sep(c, s);
        if s.has_error() {
            s.restore(sz, pos);
            s.mk_node(null_kind(), ini_sz);
            return;
        }
        if s.stack_size() > sz + 1 {
            s.mk_node(null_kind(), sz);
        }
        p_opt = if active(&EngineFault::SepByTrailingInverted) {
            !allow_trailing_sep
        } else {
            allow_trailing_sep
        };
    }
}

/// `sepByFn allowTrailingSep p sep`: zero or more elements.
pub fn sep_by_fn(allow_trailing_sep: bool, p: ParserFn, sep: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        sep_by_fn_aux(&p, &sep, allow_trailing_sep, ini_sz, true, c, s);
    })
}

/// `sepBy1Fn allowTrailingSep p sep`: one or more elements.
pub fn sep_by1_fn(allow_trailing_sep: bool, p: ParserFn, sep: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let ini_sz = s.stack_size();
        sep_by_fn_aux(&p, &sep, allow_trailing_sep, ini_sz, false, c, s);
    })
}

/// `pushNone`'s function: pushes the empty null node.
pub fn push_none_fn(_c: &ParserContext, s: &mut ParserState) {
    s.push_syntax(Syntax::mk_null_node(Vec::new()));
}

/// `skip`'s function (`{ fn := fun _ s => s }`... Lean's `skip := { fn := fun _ s => s,
/// info := epsilonInfo }`): nothing.
pub fn skip_fn(_c: &ParserContext, _s: &mut ParserState) {}
