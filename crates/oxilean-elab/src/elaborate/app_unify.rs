//! Solving the metavariables of implicit arguments by first-order unification.
//!
//! [`super::functions`] inserts a fresh metavariable for every implicit argument of a function
//! (`Eq.refl a` becomes `@Eq.refl ?α a`). Lean solves `?α` while it elaborates the application:
//! the type of the explicit argument `a` must agree with the domain of the parameter it fills,
//! and the type of the whole application must agree with the type the context expects. This
//! module does both, with [`crate::unify::unify_meta_aware`], and writes the solutions into the
//! [`ElabContext`] (from where [`super::binders`] and the declaration elaborator substitute them).
//!
//! The types compared are computed structurally ([`spine_type`]): locals, constants, literals,
//! sorts and applications of those. Where no type can be computed, nothing is solved and the
//! metavariable stays; the declaration elaborator then reports it by name.

use crate::context::ElabContext;
use crate::unify::{apply_meta_assignments, unify_meta_aware, MVAR_OFFSET};
use oxilean_kernel::{instantiate, Expr, Level, Literal, Name, Node};

use super::binders::meta_solutions;

/// The type of `expr`, computed structurally, with the solved metavariables substituted, or
/// `None` when it cannot be computed that way.
pub(crate) fn spine_type(ctx: &ElabContext, expr: &Expr) -> Option<Expr> {
    let solutions = meta_solutions(ctx);
    let ty = raw_type(ctx, expr)?;
    Some(apply_meta_assignments(&ty, &solutions))
}

/// [`spine_type`] without the substitution.
/// `ty` itself when it is a `Π`, else its weak head normal form: a function whose type is a
/// definition of a `Π` (`h : ¬(p ∨ q)` is `(p ∨ q) → False`) is applied as Lean does, so the
/// argument `Or.inl hp` gets its expected type (GK-B04: "don't know how to synthesize placeholder").
fn as_pi(ctx: &ElabContext, ty: Expr) -> Expr {
    if matches!(ty, Expr::Pi(..)) {
        ty
    } else {
        whnf_unleveled(ctx, &ty)
    }
}

/// `ty` in weak head normal form, with the universe levels of its constants removed: the
/// elaborator's constants carry none (they are read off the finished term, see
/// `super::levels`), and an unfolded definition (`Ne`, `Not`) would bring its own level
/// parameters (`@Eq.{u}`) that no declaration binds.
pub(crate) fn whnf_unleveled(ctx: &ElabContext, ty: &Expr) -> Expr {
    erase_levels(&super::field_access::whnf_in(ctx, ty))
}

pub(crate) fn raw_type(ctx: &ElabContext, expr: &Expr) -> Option<Expr> {
    match expr {
        Expr::FVar(fv) if fv.0 >= MVAR_OFFSET => None,
        Expr::FVar(fv) => ctx.lookup_fvar(*fv).map(|e| e.ty.clone()),
        Expr::Const(name, levels) => ctx.env().instantiate_const_type(name, levels),
        Expr::Lit(Literal::Nat(_)) => Some(Expr::Const(Name::str("Nat"), vec![])),
        Expr::Lit(Literal::Str(_)) => Some(Expr::Const(Name::str("String"), vec![])),
        Expr::Sort(l) => Some(Expr::Sort(Level::succ(l.clone()))),
        Expr::App(f, a) => match as_pi(ctx, raw_type(ctx, f)?) {
            Expr::Pi(_, _, _, cod) => Some(instantiate(&cod, a)),
            _ => None,
        },
        _ => None,
    }
}

/// How many definitions [`unify_into_context`] unfolds at the heads of the two sides before it
/// gives up (as `tactic/trace/leaf_apply.rs` does for `apply`).
const MAX_UNFOLDS: usize = 8;

/// Unifies `lhs` with `rhs`, recording the metavariables it solves in `ctx`. On a mismatch, a
/// side whose head is a definition (`Not`, `Ne`, a `def` of the file) is unfolded (delta, then
/// beta at the head) and the unification retried, at most [`MAX_UNFOLDS`] times. Nothing is
/// solved when they do not unify; the metavariables of both sides are then marked unchecked
/// ([`ElabContext::mark_unchecked_meta`]): a term OxiLean could not check against its expected
/// type, not an implicit argument nothing determined (the kernel or the declaration elaborator
/// reports it later).
pub(crate) fn unify_into_context(ctx: &mut ElabContext, lhs: &Expr, rhs: &Expr) -> bool {
    let before = meta_solutions(ctx);
    // The elaborator's constants carry no universe levels yet (they are read off the finished
    // term, see `super::levels`), while a type taken from the environment does: compare
    // without levels.
    let (mut lhs, mut rhs) = (erase_levels(lhs), erase_levels(rhs));
    for _ in 0..=MAX_UNFOLDS {
        let mut solutions = before.clone();
        if unify_meta_aware(&lhs, &rhs, &mut solutions).is_ok() {
            let mut fresh: Vec<(u64, Expr)> = solutions
                .into_iter()
                .filter(|(id, _)| !before.contains_key(id))
                .collect();
            fresh.sort_by_key(|(id, _)| *id);
            for (id, value) in fresh {
                ctx.assign_meta(id, value);
            }
            return true;
        }
        match unfold_one_side(ctx, &lhs, &rhs) {
            Some((l, r)) => (lhs, rhs) = (l, r),
            None => break,
        }
    }
    let mut open = Vec::new();
    open_metas(&apply_meta_assignments(&lhs, &before), &mut open);
    open_metas(&apply_meta_assignments(&rhs, &before), &mut open);
    for id in open {
        ctx.mark_unchecked_meta(id);
    }
    false
}

/// The two sides with one definition at a head unfolded: the side whose head is a definition
/// the other side's head is not (the left one first when both are); `None` when neither head
/// unfolds.
fn unfold_one_side(ctx: &ElabContext, lhs: &Expr, rhs: &Expr) -> Option<(Expr, Expr)> {
    let head = |e: &Expr| -> Option<Name> {
        let mut cur = e;
        while let Expr::App(f, _) = cur {
            cur = f;
        }
        match cur {
            Expr::Const(n, _) => Some(n.clone()),
            _ => None,
        }
    };
    let (hl, hr) = (head(lhs), head(rhs));
    if hl.is_some() && hl == hr {
        return None;
    }
    let mut tc = oxilean_kernel::TypeChecker::new(ctx.env());
    if let Some(l) = tc.unfold_definition(lhs) {
        return Some((erase_levels(&head_beta(&l)), rhs.clone()));
    }
    tc.unfold_definition(rhs)
        .map(|r| (lhs.clone(), erase_levels(&head_beta(&r))))
}

/// `e` with the beta-redexes at its head reduced.
fn head_beta(e: &Expr) -> Expr {
    let mut args = Vec::new();
    let mut head = e;
    while let Expr::App(f, a) = head {
        args.push(a.as_ref().clone());
        head = f;
    }
    let mut head = head.clone();
    while let Expr::Lam(_, _, _, body) = &head {
        let Some(a) = args.pop() else { break };
        head = instantiate(body, &a);
    }
    args.into_iter()
        .rev()
        .fold(head, |f, a| Expr::App(Node::new(f), Node::new(a)))
}

/// The ids of the metavariables of `e`.
fn open_metas(e: &Expr, out: &mut Vec<u64>) {
    match e {
        Expr::FVar(fv) if fv.0 >= MVAR_OFFSET => out.push(fv.0 - MVAR_OFFSET),
        Expr::App(f, a) => {
            open_metas(f, out);
            open_metas(a, out);
        }
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            open_metas(t, out);
            open_metas(b, out);
        }
        Expr::Let(_, t, v, b) => {
            open_metas(t, out);
            open_metas(v, out);
            open_metas(b, out);
        }
        Expr::Proj(_, _, x) => open_metas(x, out),
        _ => {}
    }
}

/// After `fun arg` was built: solves the metavariables of `fun`'s implicit arguments from the
/// type of `arg` against the domain of the parameter it fills.
pub(crate) fn unify_argument(ctx: &mut ElabContext, fun: &Expr, arg: &Expr) {
    // `(fun x => b) a`: the binder's type is the argument's type (Lean elaborates the head
    // `fun` with the binder type a metavariable, which the application then solves).
    if let Expr::Lam(_, _, binder_ty, _) = fun {
        if let Some(arg_ty) = spine_type(ctx, arg) {
            unify_into_context(ctx, binder_ty, &arg_ty);
        }
        return;
    }
    let Some(Expr::Pi(_, _, dom, _)) = spine_type(ctx, fun).map(|t| as_pi(ctx, t)) else {
        return;
    };
    if let Some(arg_ty) = spine_type(ctx, arg) {
        unify_into_context(ctx, &dom, &arg_ty);
    } else if let Expr::Lam(_, _, binder_ty, _) = arg {
        // `fun (x : A) => …` filling a parameter of type `(x : ?α) → …`: the binder types
        // agree. The parameter's type in weak head normal form: `¬¬p` is `¬p → False`.
        if let Expr::Pi(_, _, expected_binder_ty, _) = as_pi(ctx, (*dom).clone()) {
            unify_into_context(ctx, &expected_binder_ty, binder_ty);
        }
    }
}

/// `e` with every constant's universe levels removed.
pub(crate) fn erase_levels(e: &Expr) -> Expr {
    match e {
        Expr::Const(name, levels) if !levels.is_empty() => Expr::Const(name.clone(), vec![]),
        Expr::App(f, a) => Expr::App(Node::new(erase_levels(f)), Node::new(erase_levels(a))),
        Expr::Lam(bi, n, t, b) => Expr::Lam(
            *bi,
            n.clone(),
            Node::new(erase_levels(t)),
            Node::new(erase_levels(b)),
        ),
        Expr::Pi(bi, n, t, b) => Expr::Pi(
            *bi,
            n.clone(),
            Node::new(erase_levels(t)),
            Node::new(erase_levels(b)),
        ),
        Expr::Let(n, t, v, b) => Expr::Let(
            n.clone(),
            Node::new(erase_levels(t)),
            Node::new(erase_levels(v)),
            Node::new(erase_levels(b)),
        ),
        Expr::Proj(n, i, x) => Expr::Proj(n.clone(), *i, Node::new(erase_levels(x))),
        _ => e.clone(),
    }
}

/// After `expr` was elaborated where `expected` is the expected type: solves metavariables of
/// `expr`'s type against it (`Or.inl hp : p ∨ q` learns `q` from the context).
pub(crate) fn unify_with_expected(ctx: &mut ElabContext, expr: &Expr, expected: &Expr) {
    let Some(ty) = spine_type(ctx, expr) else {
        return;
    };
    unify_into_context(ctx, &ty, expected);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elaborate::{elaborate_expr, elaborate_with_expected_type};
    use oxilean_kernel::{Environment, FVarId};
    use oxilean_parse::Parser;

    fn env() -> Environment {
        let mut env = Environment::new();
        if let Err(e) = oxilean_kernel::init_builtin_env(&mut env) {
            panic!("builtin env: {e}");
        }
        env
    }

    fn parse(src: &str) -> oxilean_parse::Located<oxilean_parse::SurfaceExpr> {
        match Parser::from_source(src).parse_expr() {
            Ok(e) => e,
            Err(e) => panic!("`{src}` must parse: {e}"),
        }
    }

    fn nat() -> Expr {
        Expr::Const(Name::str("Nat"), vec![])
    }

    #[test]
    fn implicit_type_argument_is_solved_from_the_explicit_one() {
        let env = env();
        let mut ctx = ElabContext::new(&env);
        let a = ctx.push_local(Name::str("a"), nat(), None);
        let e = match elaborate_expr(&mut ctx, &parse("Eq.refl a")) {
            Ok(e) => e,
            Err(err) => panic!("{err:?}"),
        };
        let e = super::super::binders::instantiate_solved_metas(&ctx, &e);
        let expected = Expr::App(
            oxilean_kernel::Node::new(Expr::App(
                oxilean_kernel::Node::new(Expr::Const(Name::str("Eq.refl"), vec![])),
                oxilean_kernel::Node::new(nat()),
            )),
            oxilean_kernel::Node::new(Expr::FVar(a)),
        );
        assert_eq!(e, expected);
    }

    #[test]
    fn expected_type_solves_what_the_arguments_do_not() {
        let env = env();
        let mut ctx = ElabContext::new(&env);
        let (id, meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
        let a = ctx.push_local(Name::str("a"), nat(), None);
        // `?m a` has no computable type; `Eq.refl a : Eq ?α a a` against `Eq Nat a a`.
        let _ = meta;
        let eq_aa = Expr::App(
            oxilean_kernel::Node::new(Expr::App(
                oxilean_kernel::Node::new(Expr::App(
                    oxilean_kernel::Node::new(Expr::Const(Name::str("Eq"), vec![])),
                    oxilean_kernel::Node::new(nat()),
                )),
                oxilean_kernel::Node::new(Expr::FVar(a)),
            )),
            oxilean_kernel::Node::new(Expr::FVar(a)),
        );
        let e = match elaborate_with_expected_type(&mut ctx, &parse("Eq.refl a"), &eq_aa) {
            Ok(e) => e,
            Err(err) => panic!("{err:?}"),
        };
        let e = super::super::binders::instantiate_solved_metas(&ctx, &e);
        assert!(!super::super::binders::has_unsolved_meta(&e), "{e:?}");
        assert!(!ctx.is_meta_assigned(id));
    }

    #[test]
    fn mismatch_records_nothing() {
        let env = env();
        let mut ctx = ElabContext::new(&env);
        let (id, meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
        let bool_ty = Expr::Const(Name::str("Bool"), vec![]);
        let lhs = Expr::App(
            oxilean_kernel::Node::new(Expr::Const(Name::str("List"), vec![])),
            oxilean_kernel::Node::new(meta),
        );
        assert!(!unify_into_context(&mut ctx, &lhs, &bool_ty));
        assert!(!ctx.is_meta_assigned(id));
        assert!(raw_type(&ctx, &Expr::FVar(FVarId(MVAR_OFFSET + id))).is_none());
    }
}
