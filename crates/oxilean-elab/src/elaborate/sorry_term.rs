//! Lean's `sorry` in the term elaborator and in `by` blocks (see [`crate::admit`]): the term
//! `sorry` (`elabSorry`), and the proofs of `by` blocks that are admitted (`admitGoal`).

use super::binders::instantiate_solved_metas;
use super::types::ElabError;
use crate::admit::{session, AdmitReason};
use crate::context::ElabContext;
use oxilean_kernel::{Expr, Level, LocalDecl, TypeChecker};
use oxilean_parse::{ByteRange, Span, TacticBlock, TacticKind};

/// The universe of the type `ty` in the local context of `ctx` (`Prop` is level 0), when the
/// kernel can infer it (`None` while `ty` holds an unsolved metavariable).
pub(crate) fn sort_level(ctx: &ElabContext, ty: &Expr) -> Option<Level> {
    let ty = instantiate_solved_metas(ctx, ty);
    if super::binders::has_unsolved_meta(&ty) {
        return None;
    }
    let mut tc = TypeChecker::new(ctx.env());
    for entry in ctx.locals() {
        tc.push_local(LocalDecl {
            fvar: entry.fvar,
            name: entry.name.clone(),
            ty: instantiate_solved_metas(ctx, &entry.ty),
            val: entry.val.as_ref().map(|v| instantiate_solved_metas(ctx, v)),
        });
    }
    let sort = tc.infer_type(&ty).ok()?;
    match tc.whnf(&sort) {
        Expr::Sort(level) => Some(level),
        _ => None,
    }
}

/// Whether the term `sorry` elaborates as Lean's (an admitting session is open and the
/// environment declares `sorryAx`); otherwise `sorry` is an ordinary name, as before.
pub(crate) fn admits_sorry(ctx: &ElabContext) -> bool {
    session::enabled_for(ctx.env())
}

/// The term `sorry` at `span` against `expected` (a fresh type when unknown): Lean's
/// `elabSorry`, a unique labeled sorry the user wrote.
pub(crate) fn elaborate_sorry(
    ctx: &mut ElabContext,
    expected: Option<&Expr>,
    span: &Span,
) -> Result<Expr, ElabError> {
    let ty = match expected {
        Some(ty) => instantiate_solved_metas(ctx, ty),
        None => {
            let (_id, ty) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
            ty
        }
    };
    let level = sort_level(ctx, &ty);
    session::user_sorry(&ty, level, session::bytes_of_span(span)).ok_or_else(|| {
        ElabError::not_elaborated(
            "OxiLean could not admit this `sorry` (no admitting session is open)",
        )
    })
}

/// The tactic `sorry` / `admit` when it is the whole block (`by sorry`): its byte range.
fn lone_sorry(block: &TacticBlock) -> Option<Option<ByteRange>> {
    match block.items() {
        [node] => match &node.kind {
            TacticKind::Call(call) if matches!(call.name.as_str(), "sorry" | "admit") => {
                Some(node.bytes)
            }
            _ => None,
        },
        _ => None,
    }
}

/// The admitted proof of the `by` block `block` proving `goal_ty`, in an admitting session:
/// - a block that failed (`failed` is [`AdmitReason::ProofFailed`], or
///   [`AdmitReason::UnsupportedTactic`] when every error it reported is the named outcome
///   "unsupported"): Lean's `admitGoal` after the error;
/// - `by sorry` / `by admit` alone: the user's sorry at the tactic, as Lean builds it;
/// - any other solved block without a proof term ([`AdmitReason::TacticWithoutTerm`]).
///
/// `user_sorries` are the user's `sorry`s that ran inside the block. `None` outside a session
/// (or without `sorryAx` in the environment): the caller keeps its old behaviour.
pub(crate) fn admitted_proof(
    ctx: &mut ElabContext,
    block: &TacticBlock,
    goal_ty: &Expr,
    failed: Option<AdmitReason>,
    user_sorries: Vec<Option<ByteRange>>,
) -> Option<Expr> {
    if !admits_sorry(ctx) {
        return None;
    }
    let ty = instantiate_solved_metas(ctx, goal_ty);
    let level = sort_level(ctx, &ty);
    if let Some(reason) = failed {
        return session::admitted_block(&ty, level, block.bytes, reason, user_sorries);
    }
    if let Some(bytes) = lone_sorry(block) {
        return session::user_sorry(&ty, level, bytes);
    }
    session::admitted_block(
        &ty,
        level,
        block.bytes,
        AdmitReason::TacticWithoutTerm,
        user_sorries,
    )
}
