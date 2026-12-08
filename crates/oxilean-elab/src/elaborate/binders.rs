//! Closing a binder: turning the free variable the elaborator opened for it back into a bound
//! variable.
//!
//! While the body of a `fun`, `∀`, `let`, `have`, a `do` binding or a `where` function is
//! elaborated, its binder is a local of the [`ElabContext`]: the body refers to it as an
//! `Expr::FVar`. When the binder closes, every occurrence must become the de Bruijn index of the
//! binder (`BVar 0` directly under it), or the term keeps a free variable that names nothing
//! once the context is popped (the kernel refuses such a declaration: "free variable in
//! kernel-checked declaration").
//!
//! Order matters: first the metavariables already solved are replaced by their solutions (a
//! solution can mention the binder's variable), then the variable is abstracted.

use crate::context::ElabContext;
use crate::unify::{apply_meta_assignments, MVAR_OFFSET};
use oxilean_kernel::{abstract_expr, instantiate, Expr, FVarId};
use std::collections::HashMap;

/// The solved metavariables of `ctx`, keyed by metavariable id.
pub(crate) fn meta_solutions(ctx: &ElabContext) -> HashMap<u64, Expr> {
    ctx.meta_assignments()
        .into_iter()
        .map(|(id, e)| (id, e.clone()))
        .collect()
}

/// `expr` with every solved metavariable of `ctx` replaced by its solution (recursively).
pub(crate) fn instantiate_solved_metas(ctx: &ElabContext, expr: &Expr) -> Expr {
    let solutions = meta_solutions(ctx);
    if solutions.is_empty() {
        return expr.clone();
    }
    apply_meta_assignments(expr, &solutions)
}

/// `body` (elaborated with `fvar` in the context) closed over the binder of `fvar`: the solved
/// metavariables replaced, then `fvar` abstracted to the binder's index.
pub(crate) fn close_binder(ctx: &ElabContext, fvar: FVarId, body: &Expr) -> Expr {
    abstract_expr(&instantiate_solved_metas(ctx, body), fvar)
}

/// The type `cod` of a Pi body opened with `fvar`: `BVar 0` replaced by the variable, so the
/// body can be elaborated against it in the context where `fvar` is a local.
pub(crate) fn open_binder(cod: &Expr, fvar: FVarId) -> Expr {
    instantiate(cod, &Expr::FVar(fvar))
}

/// Whether `expr` still mentions an unsolved metavariable (an `FVar` at or above
/// [`MVAR_OFFSET`]).
pub(crate) fn has_unsolved_meta(expr: &Expr) -> bool {
    match expr {
        Expr::FVar(fv) => fv.0 >= MVAR_OFFSET,
        Expr::App(f, a) => has_unsolved_meta(f) || has_unsolved_meta(a),
        Expr::Lam(_, _, ty, body) | Expr::Pi(_, _, ty, body) => {
            has_unsolved_meta(ty) || has_unsolved_meta(body)
        }
        Expr::Let(_, ty, val, body) => {
            has_unsolved_meta(ty) || has_unsolved_meta(val) || has_unsolved_meta(body)
        }
        Expr::Proj(_, _, inner) => has_unsolved_meta(inner),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elaborate::elaborate_expr;
    use oxilean_kernel::{BinderInfo, Environment, Name};
    use oxilean_parse::Parser;

    fn elab(src: &str) -> Expr {
        let mut env = Environment::new();
        if let Err(e) = oxilean_kernel::init_builtin_env(&mut env) {
            panic!("builtin env: {e}");
        }
        let mut ctx = ElabContext::new(&env);
        let mut parser = Parser::from_source(src);
        let expr = match parser.parse_expr() {
            Ok(e) => e,
            Err(e) => panic!("`{src}` must parse: {e}"),
        };
        match elaborate_expr(&mut ctx, &expr) {
            Ok(e) => e,
            Err(e) => panic!("`{src}` must elaborate: {e:?}"),
        }
    }

    /// Whether `e` mentions a local's free variable (not a metavariable).
    fn has_local_fvar(e: &Expr) -> bool {
        match e {
            Expr::FVar(fv) => fv.0 < MVAR_OFFSET,
            Expr::App(f, a) => has_local_fvar(f) || has_local_fvar(a),
            Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => has_local_fvar(t) || has_local_fvar(b),
            Expr::Let(_, t, v, b) => has_local_fvar(t) || has_local_fvar(v) || has_local_fvar(b),
            Expr::Proj(_, _, i) => has_local_fvar(i),
            _ => false,
        }
    }

    fn nat() -> Expr {
        Expr::Const(Name::str("Nat"), vec![])
    }

    #[test]
    fn nested_lambda_refers_to_outer_binder_by_index() {
        let e = elab("fun (a : Nat) (b : Nat) => a");
        let expected = Expr::Lam(
            BinderInfo::Default,
            Name::str("a"),
            oxilean_kernel::Node::new(nat()),
            oxilean_kernel::Node::new(Expr::Lam(
                BinderInfo::Default,
                Name::str("b"),
                oxilean_kernel::Node::new(nat()),
                oxilean_kernel::Node::new(Expr::BVar(1)),
            )),
        );
        assert_eq!(e, expected);
    }

    #[test]
    fn binder_types_are_closed_too() {
        // `h : a = a` mentions the outer binder in its type.
        let e = elab("fun (a : Nat) (h : a = a) => h");
        assert!(!has_local_fvar(&e), "{e:?}");
        match &e {
            Expr::Lam(_, _, _, inner) => match inner.as_ref() {
                Expr::Lam(_, _, h_ty, body) => {
                    assert!(format!("{h_ty:?}").contains("BVar(0)"), "{h_ty:?}");
                    assert_eq!(body.as_ref(), &Expr::BVar(0));
                }
                other => panic!("inner lambda expected, got {other:?}"),
            },
            other => panic!("lambda expected, got {other:?}"),
        }
    }

    #[test]
    fn pi_and_let_are_closed() {
        let pi = elab("forall (a : Nat), a = a");
        assert!(!has_local_fvar(&pi), "{pi:?}");
        let pi2 = elab("forall (a : Nat) (b : Nat), Eq a b");
        assert!(!has_local_fvar(&pi2), "{pi2:?}");
        let le = elab("let x : Nat := Nat.zero in x");
        assert!(!has_local_fvar(&le), "{le:?}");
    }

    #[test]
    fn opening_a_codomain_names_the_local() {
        let cod = Expr::App(
            oxilean_kernel::Node::new(nat()),
            oxilean_kernel::Node::new(Expr::BVar(0)),
        );
        let opened = open_binder(&cod, FVarId(7));
        assert_eq!(
            opened,
            Expr::App(
                oxilean_kernel::Node::new(nat()),
                oxilean_kernel::Node::new(Expr::FVar(FVarId(7)))
            )
        );
        assert_eq!(abstract_expr(&opened, FVarId(7)), cod);
    }

    #[test]
    fn unsolved_metas_are_seen() {
        assert!(has_unsolved_meta(&Expr::FVar(FVarId(MVAR_OFFSET + 3))));
        assert!(!has_unsolved_meta(&Expr::FVar(FVarId(3))));
    }
}
