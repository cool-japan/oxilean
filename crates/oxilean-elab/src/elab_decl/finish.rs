//! The last step of elaborating a declaration: every term made closed.

use super::types::DeclElabError;
use crate::context::ElabContext;
use crate::elaborate::binders::{has_unsolved_meta, instantiate_solved_metas};
use crate::elaborate::levels::infer_universe_levels;
use crate::elaborate::ElabError;
use crate::unify::{apply_meta_assignments, MVAR_OFFSET};
use oxilean_kernel::{Environment, Expr};
use std::collections::HashMap;

/// `term` (the `part` of declaration `decl`: "type", "value", "proof") with the solved
/// metavariables of `ctx` substituted. A metavariable no unification solved (an implicit
/// argument nothing determined) is an error naming the declaration, not a free variable the
/// kernel would reject without saying why.
pub(super) fn finish_term(
    ctx: &ElabContext,
    decl: &str,
    part: &str,
    term: &Expr,
) -> Result<Expr, DeclElabError> {
    // Every message names the declaration as Lean's `Name.toString` prints it (S2-08).
    let shown = oxilean_parse::lean_name::to_lean_string(decl);
    let decl = shown.as_str();
    let term = instantiate_solved_metas(ctx, term);
    let term = infer_universe_levels(ctx.env(), &term);
    if has_unsolved_meta(&term) {
        let mut open = Vec::new();
        unsolved_metas(&term, &mut open);
        if open.iter().all(|id| ctx.is_failed_proof(*id)) {
            return Err(DeclElabError::Limit(crate::verdict::Limit::new(
                crate::verdict::LimitKind::CouldNotCheck,
                tactic_failure_message(part, decl),
            )));
        }
        // The motive of a term `match` that nothing determined: the `match` was not compiled
        // (it is no implicit argument of the user's; round 3, S1-10).
        if open
            .iter()
            .any(|id| ctx.is_match_motive(*id) && !ctx.is_failed_proof(*id))
        {
            return Err(match_not_compiled_error().into());
        }
        // An open metavariable that took part in a unification against an expected type that
        // failed: the term was not checked, it is no implicit argument nothing determined
        // (S1-10 of round 3).
        if open
            .iter()
            .any(|id| ctx.is_unchecked_meta(*id) && !ctx.is_failed_proof(*id))
        {
            return Err(DeclElabError::Limit(crate::verdict::Limit::new(
                crate::verdict::LimitKind::CouldNotCheck,
                format!("OxiLean could not check the {part} of '{decl}' against its expected type"),
            )));
        }
        // Each kind of metavariable has its own sentence (S2-06 of round 3): the implicit
        // argument sentence only when every open one is an implicit argument of a constant.
        let place = format!("the {part} of '{decl}'");
        let origin = open
            .iter()
            .map(|id| ctx.meta_origin(*id))
            .find(|o| *o != crate::context::MetaOrigin::ImplicitArgument)
            .unwrap_or(crate::context::MetaOrigin::ImplicitArgument);
        return Err(ElabError::not_elaborated(origin.sentence(&place)).into());
    }
    Ok(term)
}

/// A term `match` whose motive nothing determined: OxiLean builds `T.casesOn ?motive …` from
/// the alternatives, and only Lean's match compilation (not ported) builds the real term.
pub(crate) fn match_not_compiled_error() -> ElabError {
    ElabError::not_elaborated(
        "OxiLean does not elaborate this `match` yet: it needs Lean's match compilation, which \
         is not ported",
    )
}

/// An implicit argument of `place` that no unification determined: only Lean's unifier
/// (postponed metavariables, not ported yet) could tell whether Lean determines it.
pub(crate) fn implicit_failed_error(place: &str) -> ElabError {
    ElabError::not_elaborated(crate::context::MetaOrigin::ImplicitArgument.sentence(place))
}

/// The error of a declaration whose only open metavariables are the proofs of `by` blocks that
/// failed: the steps report why (see [`is_tactic_failure`]).
fn tactic_failure_message(part: &str, decl: &str) -> String {
    format!("the {part} of '{decl}{TACTIC_FAILURE_SUFFIX}")
}

const TACTIC_FAILURE_SUFFIX: &str = "' has tactic errors";

/// Whether `err` is the error `finish_term` gives a declaration whose `by` blocks failed (and
/// nothing else is open): the frontend reports the failing steps instead.
pub fn is_tactic_failure(err: &DeclElabError) -> bool {
    matches!(err, DeclElabError::Limit(l) if l.what.ends_with(TACTIC_FAILURE_SUFFIX))
}

/// The metavariable ids in `e`.
fn unsolved_metas(e: &Expr, out: &mut Vec<u64>) {
    match e {
        Expr::FVar(fv) if fv.0 >= MVAR_OFFSET => out.push(fv.0 - MVAR_OFFSET),
        Expr::App(f, a) => {
            unsolved_metas(f, out);
            unsolved_metas(a, out);
        }
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            unsolved_metas(t, out);
            unsolved_metas(b, out);
        }
        Expr::Let(_, t, v, b) => {
            unsolved_metas(t, out);
            unsolved_metas(v, out);
            unsolved_metas(b, out);
        }
        Expr::Proj(_, _, x) => unsolved_metas(x, out),
        _ => {}
    }
}

/// [`finish_term`] for a type the inferencer produced (after which the context is no longer
/// available): `solutions` are the solved metavariables taken before.
pub(super) fn finish_inferred_type(
    env: &Environment,
    decl: &str,
    ty: Expr,
    solutions: &HashMap<u64, Expr>,
) -> Result<Expr, DeclElabError> {
    let ty = apply_meta_assignments(&ty, solutions);
    let ty = infer_universe_levels(env, &ty);
    if has_unsolved_meta(&ty) {
        return Err(implicit_failed_error(&format!(
            "the type of '{}'",
            oxilean_parse::lean_name::to_lean_string(decl)
        ))
        .into());
    }
    Ok(ty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_kernel::{Level, Name};

    #[test]
    fn solved_metas_are_substituted_and_unsolved_ones_named() {
        let env = Environment::new();
        let mut ctx = ElabContext::new(&env);
        let (solved, solved_meta) = ctx.fresh_meta(Expr::Sort(Level::zero()));
        let (_unsolved, unsolved_meta) = ctx.fresh_meta(Expr::Sort(Level::zero()));
        let nat = Expr::Const(Name::str("Nat"), vec![]);
        ctx.assign_meta(solved, nat.clone());
        assert_eq!(finish_term(&ctx, "d", "type", &solved_meta).ok(), Some(nat));
        match finish_term(&ctx, "d", "value", &unsolved_meta) {
            Err(DeclElabError::Elab(ElabError::Limit(limit))) => {
                assert!(limit.what.contains("value of 'd'"), "{}", limit.what);
            }
            other => panic!("expected a named error, got {other:?}"),
        }
    }

    #[test]
    fn a_failed_block_is_named_and_does_not_mask_other_metas() {
        let env = Environment::new();
        let mut ctx = ElabContext::new(&env);
        let (proof, proof_meta) = ctx.fresh_meta(Expr::Sort(Level::zero()));
        let (_other, other_meta) = ctx.fresh_meta(Expr::Sort(Level::zero()));
        ctx.mark_failed_proof(proof);
        match finish_term(&ctx, "t", "proof", &proof_meta) {
            Err(e) => assert!(is_tactic_failure(&e), "{e}"),
            Ok(t) => panic!("a failed block must stay an error, got {t:?}"),
        }
        let both = Expr::App(
            oxilean_kernel::Node::new(proof_meta.clone()),
            oxilean_kernel::Node::new(other_meta),
        );
        match finish_term(&ctx, "t", "proof", &both) {
            Err(e) => assert!(!is_tactic_failure(&e) && implicit_failed(&e), "{e}"),
            Ok(t) => panic!("an unsolved implicit must stay an error, got {t:?}"),
        }
        // The next declaration has its own context: its metavariable 0 is not a failed block.
        let next = ElabContext::new(&env);
        match finish_term(&next, "d", "value", &proof_meta) {
            Err(e) => assert!(!is_tactic_failure(&e) && implicit_failed(&e), "{e}"),
            Ok(t) => panic!("an unsolved implicit must stay an error, got {t:?}"),
        }
    }

    #[test]
    fn an_open_match_motive_is_no_implicit_argument() {
        let (env, _) = crate::frontend::environment(crate::frontend::EnvSetup::Prelude);
        let parse = |src: &str| match oxilean_parse::Parser::from_source(src).parse_decl() {
            Ok(d) => d.value,
            Err(e) => panic!("parse {src}: {e}"),
        };
        for src in [
            "def oops (n : Nat) : Nat := match n with\n  | 0 => 0\n  | _ => 1",
            "def pick (b : Bool) : Nat := match b with\n  | true => 1\n  | false => 0",
            "theorem same (n : Nat) : n = n := match n with\n  | 0 => rfl\n  | _ => rfl",
        ] {
            match elaborate_decl_for_test(&env, &parse(src)) {
                Err(e) => {
                    let text = e.to_string();
                    assert!(!implicit_failed(&e), "{src}: {text}");
                    assert!(text.contains("this `match` yet"), "{src}: {text}");
                }
                Ok(p) => panic!("{src}: OxiLean does not compile a `match`, got {p:?}"),
            }
        }
    }

    fn elaborate_decl_for_test(
        env: &Environment,
        decl: &oxilean_parse::Decl,
    ) -> Result<crate::elab_decl::PendingDecl, DeclElabError> {
        crate::elab_decl::elaborate_decl(env, decl)
    }

    /// Whether `e` is the undetermined implicit argument error.
    fn binder_failed(e: &DeclElabError, name: &str) -> bool {
        let start = format!("could not determine the type of the binder `{name}`");
        matches!(e.elab_error(), Some(ElabError::Limit(l)) if l.what.starts_with(&start))
    }

    fn implicit_failed(e: &DeclElabError) -> bool {
        matches!(e.elab_error(), Some(ElabError::Limit(l)) if l.what.starts_with("could not determine an implicit argument"))
    }

    #[test]
    fn a_failed_block_does_not_leak_into_the_next_declaration() {
        use crate::elab_decl::elaborate_decl;
        let (env, _) = crate::frontend::environment(crate::frontend::EnvSetup::Prelude);
        let parse = |src: &str| match oxilean_parse::Parser::from_source(src).parse_decl() {
            Ok(d) => d.value,
            Err(e) => panic!("parse {src}: {e}"),
        };
        let failing = parse("theorem f (p q : Prop) (hp : p) : q := by\n  exact hp");
        match elaborate_decl(&env, &failing) {
            Err(e) => assert!(is_tactic_failure(&e), "{e}"),
            Ok(p) => panic!("a failing proof must be rejected, got {p:?}"),
        }
        let unsolved = parse("def d (a) : Type := Prop");
        match elaborate_decl(&env, &unsolved) {
            // Lean: "Failed to infer type of binder `a`" (S2-06: the binder's own sentence).
            Err(e) => assert!(!is_tactic_failure(&e) && binder_failed(&e, "a"), "{e}"),
            Ok(p) => panic!("`def d (a)` must be rejected, got {p:?}"),
        }
    }
}
