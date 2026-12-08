//! `by` blocks: the goal they prove, run through the traced tactic evaluator.
//!
//! The block's goal is the expected type of the term the block stands for, in the current local
//! context (every local with the free variable it stands for, so the goal prints with its
//! names). The tactic tree of the block runs in [`crate::tactic::trace::Walker`] with the
//! context as its term elaborator; when a recorder is installed (a declaration traced by
//! [`crate::elab_decl::elaborate_decl_traced`]) every step is recorded.
//!
//! The tactic engine builds no proof terms. A block that closes every goal is assigned a proof
//! term reconstructed from the certificate of a decision procedure when there is one (`omega`,
//! `linarith`, `polyrith`, a kernel-checked direct proof). A block that fails (goals left, or a
//! step error reported in it or in a `by` nested in one of its terms, even when recovery admitted
//! the goal) is failed.
//!
//! In an admitting session (the frontend's, see [`crate::admit`]) the proof of a block without a
//! term is Lean's sorry ([`super::sorry_term::admitted_proof`]): after a failure, Lean's
//! `admitGoal` (the step errors are the diagnostics, and the declaration is still added); for
//! `by sorry` alone, the user's sorry; for any other solved block, a sorry recorded as
//! [`crate::admit::AdmitReason::TacticWithoutTerm`], which the frontend reports. Without a
//! session (the legacy pipelines, callers outside the frontend) a failed block leaves its proof
//! metavariable unassigned and is recorded as failed on the context
//! ([`ElabContext::mark_failed_proof`]), so the declaration elaborator gives "the proof of '…' has
//! tactic errors", and a solved one is the `sorry` constant, as before. A block inside a tactic's
//! term argument
//! (`exact ⟨by omega, by omega⟩`) is proved by a placeholder of its goal type instead (see
//! [`super::tactic_terms`]), whether it succeeded or failed, so the enclosing tactic goes on.

use super::binders::{has_unsolved_meta, instantiate_solved_metas};
use super::levels::infer_universe_levels_in;
use super::sorry_term::admitted_proof;
use super::tactic_terms::{self, CtxTermElab};
use super::types::ElabError;
use crate::admit::AdmitReason;
use crate::context::{ElabContext, LocalKind};
use crate::tactic::trace::{infos::push_trace_infos, recorder, StepErrorKind, Walker};
use crate::tactic::{Goal, TacticState};
use oxilean_kernel::{Expr, FVarId, Level, Name};
use oxilean_parse::{SeqKind, TacticBlock};
use std::collections::HashMap;

/// Elaborates `by tacs` against the expected type of the context.
pub(crate) fn elaborate_by_tactic(
    ctx: &mut ElabContext,
    block: &TacticBlock,
) -> Result<Expr, ElabError> {
    let goal_ty = match ctx.expected_type() {
        Some(ty) => {
            let ty = ty.clone();
            instantiate_solved_metas(ctx, &ty)
        }
        None => {
            let (_ty_id, ty_meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
            ty_meta
        }
    };
    // A `by` cut by a block comment that never ends inside a tactic's term: Lean's partial
    // syntax is the `by` atom alone, and elaborating it throws, so the enclosing tactic fails
    // (`tui-r3-parse-work/p4c/c2b_exact_by.lean`). A block standing for a whole body is the
    // walker's (`Walker::run_block`).
    if block.seq.kind == SeqKind::Missing && tactic_terms::in_session() {
        return Err(
            match crate::verdict::certify_confirmed(
                crate::verdict::ConfirmedClass::ByCutByComment,
                true,
            ) {
                Ok(cert) => ElabError::User(crate::verdict::UserError {
                    cert,
                    message: crate::tactic::trace::BY_NOT_ELABORATED.to_string(),
                    subject: None,
                }),
                Err(limit) => ElabError::Limit(limit),
            },
        );
    }
    let (proof_id, proof_meta) = ctx.fresh_meta(goal_ty.clone());
    if tactic_terms::in_session() && has_unsolved_meta(&goal_ty) {
        tactic_terms::postpone(proof_id, goal_ty, block, ctx.locals().to_vec());
        return Ok(proof_meta);
    }
    run_block(ctx, block, &goal_ty, proof_id);
    Ok(proof_meta)
}

/// The goal of a block proving `goal_ty` in the local context of `ctx`.
fn block_goal(ctx: &ElabContext, goal_ty: &Expr) -> Goal {
    // The types with the solved metavariables substituted and universe levels on the constants
    // (as the terms the tactics elaborate get them), so the kernel compares like with like.
    let env = ctx.env();
    let mut types: HashMap<FVarId, Expr> = HashMap::new();
    let prepare = |types: &HashMap<FVarId, Expr>, e: &Expr| {
        infer_universe_levels_in(env, &instantiate_solved_metas(ctx, e), types)
    };
    let mut goal = Goal::new(Name::str("main"), Expr::Sort(Level::zero()));
    for entry in ctx.locals() {
        if entry.kind == LocalKind::Auxiliary {
            continue;
        }
        let ty = prepare(&types, &entry.ty);
        types.insert(entry.fvar, ty.clone());
        goal.add_local(entry.name.clone(), entry.fvar, ty);
        if let Some(val) = entry.val.as_ref().map(|v| prepare(&types, v)) {
            if let Some(slot) = goal
                .local_ctx
                .iter_mut()
                .rev()
                .find(|(n, _, _)| n == &entry.name)
            {
                slot.2 = Some(val);
            }
        }
    }
    goal.target = prepare(&types, goal_ty);
    goal
}

/// Runs `block` on the goal `goal_ty` and assigns the proof metavariable `proof_id` (see the
/// module documentation).
pub(crate) fn run_block(ctx: &mut ElabContext, block: &TacticBlock, goal_ty: &Expr, proof_id: u64) {
    let goal = block_goal(ctx, goal_ty);
    let hyps: Vec<(Name, Expr)> = goal.hypotheses.clone();
    let locals: Vec<(oxilean_kernel::FVarId, Name, Expr)> = ctx
        .locals()
        .iter()
        .map(|entry| (entry.fvar, entry.name.clone(), entry.ty.clone()))
        .collect();
    let mut state = TacticState::new();
    state.add_goal(goal);
    // A context with an info-tree builder and no declaration recorder records this block itself.
    let own_recorder = ctx.info_builder_mut().is_some() && !recorder::is_active();
    if own_recorder {
        recorder::begin("", &[block]);
    }
    let env = ctx.env_ref();
    let decl = recorder::decl_name().unwrap_or_default();
    let parent = recorder::current_focus();
    let nested = tactic_terms::in_session();
    let errors_before = ctx.tactic_errors();
    let unsupported_before = ctx.tactic_unsupported();
    let user_mark = crate::admit::session::user_mark();
    let (outcome, reported, orphaned) = {
        let mut elab = CtxTermElab::new(ctx);
        let mut walker = Walker::new(env, &mut elab, decl);
        if nested {
            let recover = tactic_terms::err_to_sorry();
            walker.recover = recover;
            walker.err_to_sorry = recover;
        }
        let outcome = walker.run_block(state, block, parent);
        (
            outcome,
            (walker.reported_errors(), walker.reported_unsupported()),
            walker.orphaned_abort(),
        )
    };
    ctx.note_tactic_errors(reported.0);
    ctx.note_tactic_unsupported(reported.1);
    // A block whose steps reported an error (here or in a `by` nested in one of its terms) is
    // failed even when recovery admitted every goal: its errors are the diagnostics, and no
    // proof is assigned.
    let failed = !outcome.solved || ctx.tactic_errors() > errors_before;
    // Admitted for an unsupported step only when every error reported in the block (nested
    // blocks included) is the named outcome "unsupported": nothing of the user's proof failed.
    let errors = ctx.tactic_errors() - errors_before;
    let unsupported = ctx.tactic_unsupported() - unsupported_before;
    let failure_reason = if errors > 0 && errors == unsupported {
        AdmitReason::UnsupportedTactic
    } else {
        AdmitReason::ProofFailed
    };
    if own_recorder {
        let trace = recorder::finish();
        if let Some(builder) = ctx.info_builder_mut() {
            push_trace_infos(builder, &trace, &|step| match step.bytes {
                Some(b) => (b.start, b.end),
                None => (step.span.start, step.span.end),
            });
        }
    }
    let user_sorries = crate::admit::session::user_sorries_since(user_mark);
    if nested && !outcome.solved && !tactic_terms::err_to_sorry() {
        // The failure of the nested block is the failure of the term it stands in, charged as
        // the block's was.
        let error = match outcome.fail.as_ref() {
            Some(f) => match &f.kind {
                StepErrorKind::Failed(cert) | StepErrorKind::UnsolvedGoals(cert) => {
                    ElabError::User(crate::verdict::UserError {
                        cert: cert.clone(),
                        message: f.message.clone(),
                        subject: None,
                    })
                }
                StepErrorKind::NotChecked(limit) => ElabError::Limit(limit.clone()),
                StepErrorKind::Unsupported(_) => ElabError::limit(
                    crate::verdict::LimitKind::UnsupportedTactic,
                    f.message.clone(),
                ),
            },
            None => ElabError::could_not_check("the nested tactic block failed"),
        };
        tactic_terms::note_nested_failure(error);
    }
    if nested {
        let fvar = ctx.fresh_fvar_id();
        tactic_terms::add_placeholder(fvar, goal_ty.clone());
        ctx.assign_meta(proof_id, Expr::FVar(fvar));
        return;
    }
    // An aborted `all_goals` dropped goals of an earlier run that nothing assigns: Lean's kernel
    // rejects the declaration ("declaration has metavariables") and does not add it. The block
    // is admitted as any failed block; the frontend leaves the declaration out.
    if failed && orphaned {
        crate::admit::session::note_orphaned();
    }
    if failed {
        match admitted_proof(ctx, block, goal_ty, Some(failure_reason), user_sorries) {
            Some(term) => ctx.assign_meta(proof_id, term),
            None => ctx.mark_failed_proof(proof_id),
        }
        return;
    }
    let term = match proof_from_certificate(ctx, &outcome.state, goal_ty, &hyps, &locals) {
        Some(term) => term,
        None => admitted_proof(ctx, block, goal_ty, None, user_sorries).unwrap_or_else(|| {
            crate::admit::placeholder(
                goal_ty,
                None,
                crate::admit::session::bytes_of_span(&block.span),
                crate::admit::Placeholder::TacticProofWithoutTerm,
            )
        }),
    };
    ctx.assign_meta(proof_id, term);
}

/// A proof term reconstructed from the certificate a decision procedure left, when there is one
/// and it checks.
fn proof_from_certificate(
    ctx: &ElabContext,
    final_state: &TacticState,
    goal_ty: &Expr,
    hyps: &[(Name, Expr)],
    locals: &[(oxilean_kernel::FVarId, Name, Expr)],
) -> Option<Expr> {
    match &final_state.certificate {
        Some(oxilean_meta::ProofCertificate::Direct(proof)) => {
            // Kernel-verify the direct proof term before using it, with the locals in scope.
            let mut checker = oxilean_kernel::TypeChecker::new(ctx.env());
            for (fvar, name, ty) in locals {
                checker.push_local(oxilean_kernel::LocalDecl {
                    fvar: *fvar,
                    name: name.clone(),
                    ty: ty.clone(),
                    val: None,
                });
            }
            let ty = checker.infer_type(proof).ok()?;
            checker.is_def_eq(&ty, goal_ty).then(|| proof.clone())
        }
        Some(oxilean_meta::ProofCertificate::Omega(cert)) => {
            crate::tactic::proof_recon::omega_proof_to_expr(cert, goal_ty, hyps, locals, ctx.env())
        }
        Some(oxilean_meta::ProofCertificate::Linarith(cert)) => {
            // Farkas reconstruction from the certificate's hypothesis provenance; `None` when a
            // source is not a hypothesis or the kernel rejects the candidate.
            crate::tactic::proof_recon::farkas::farkas_cert_to_expr(
                cert,
                goal_ty,
                hyps,
                locals,
                ctx.env(),
            )
        }
        Some(oxilean_meta::ProofCertificate::Polyrith(cert)) => {
            crate::tactic::proof_recon::polyrith::polyrith_cert_to_expr(
                cert,
                goal_ty,
                hyps,
                locals,
                ctx.env(),
            )
        }
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::{environment, EnvSetup};
    use crate::info_tree::{InfoData, InfoTree, InfoTreeBuilder};
    use oxilean_kernel::BinderInfo;
    use oxilean_parse::Parser;

    /// The `TacticInfo` nodes of `tree` in pre-order: (start, end, hypothesis names of the first
    /// goal before, number of goals after).
    fn tactic_nodes(tree: &InfoTree, out: &mut Vec<(usize, usize, Vec<String>, usize)>) {
        if let InfoTree::Node { info, children } = tree {
            if let InfoData::TacticInfo {
                state_before,
                state_after,
            } = &info.data
            {
                let hyps = state_before
                    .goals
                    .first()
                    .map(|g| g.hypotheses.iter().map(|(n, _)| n.to_string()).collect())
                    .unwrap_or_default();
                out.push((
                    info.stx_range.0,
                    info.stx_range.1,
                    hyps,
                    state_after.goals.len(),
                ));
            }
            for c in children {
                tactic_nodes(c, out);
            }
        }
    }

    #[test]
    fn a_context_with_an_info_builder_gets_one_tactic_info_per_step() {
        let (env, _) = environment(EnvSetup::Prelude);
        let mut ctx = ElabContext::new(&env);
        let p = ctx.push_local(Name::str("p"), Expr::Sort(Level::zero()), None);
        let goal = Expr::Pi(
            BinderInfo::Default,
            Name::str("a"),
            oxilean_kernel::Node::new(Expr::FVar(p)),
            oxilean_kernel::Node::new(Expr::FVar(p)),
        );
        let src = "by\n  intro h\n  exact h";
        let mut parser = Parser::from_source(src);
        let term = match parser.parse_expr() {
            Ok(t) => t,
            Err(e) => panic!("parse: {e:?}"),
        };
        ctx.set_info_builder(InfoTreeBuilder::new());
        let result = super::super::functions::elaborate_with_expected_type(&mut ctx, &term, &goal);
        assert!(result.is_ok(), "{result:?}");
        let Some(mut builder) = ctx.take_info_builder() else {
            panic!("the builder is gone")
        };
        let trees = builder.finish();
        let mut nodes = Vec::new();
        for t in &trees {
            tactic_nodes(t, &mut nodes);
        }
        // As Lean's info tree: the block, its `by` token (0..2), `intro h` (offsets 5..12) and
        // its one part (the same range), `exact h` (15..22).
        assert_eq!(nodes.len(), 5, "{nodes:?}");
        assert_eq!((nodes[1].0, nodes[1].1), (0, 2));
        assert_eq!((nodes[2].0, nodes[2].1), (5, 12));
        assert_eq!(nodes[2].2, vec!["p".to_string()]);
        assert_eq!((nodes[3].0, nodes[3].1), (5, 12));
        assert_eq!((nodes[4].0, nodes[4].1), (15, 22));
        assert_eq!(nodes[4].2, vec!["p".to_string(), "h".to_string()]);
        assert_eq!(nodes[4].3, 0);
        // Without a builder nothing is recorded and no recorder is left behind.
        assert!(!recorder::is_active());
    }
}
