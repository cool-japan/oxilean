//! Elaborating an application against an expected type, the expected type first.
//!
//! Lean's application elaborator unifies the expected type with the result type of the
//! function *before* it elaborates the arguments, when that result type does not depend on the
//! explicit arguments ("propagate the expected type"). This is what fixes an implicit argument
//! that only the expected type determines: in `Exists.intro n (Eq.refl n)` against
//! `∃ m, m = n`, the motive `p` comes from `Exists p =?= Exists (fun m => m = n)`. Solving it
//! from the arguments instead would pick a wrong first-order solution (`p := Eq n`).
//!
//! [`elaborate_app_with_expected`] does this for a spine `f a₁ … aₙ` of explicit arguments:
//! it inserts the implicit arguments of `f` along its type, propagates the expected type, then
//! elaborates each argument against its parameter's type. When the spine has another shape
//! (named or `@` arguments, a head whose type is not known, more arguments than parameters) it
//! returns `None` and the caller elaborates the application as usual.

use crate::context::ElabContext;
use oxilean_kernel::{instantiate, BinderInfo, Expr, Node};
use oxilean_parse::{Located, SurfaceExpr};

use super::app_unify::{spine_type, unify_argument, unify_into_context};
use super::binders::{has_unsolved_meta, instantiate_solved_metas};
use super::functions::{
    elaborate_expr, elaborate_with_expected_type, insert_implicit_args, is_bare_reference,
    try_synthesize_or_meta,
};
use super::types::ElabError;

/// The head and the explicit arguments of a surface application spine.
fn surface_spine(
    expr: &Located<SurfaceExpr>,
) -> (&Located<SurfaceExpr>, Vec<&Located<SurfaceExpr>>) {
    let mut args = Vec::new();
    let mut cur = expr;
    while let SurfaceExpr::App(f, a) = &cur.value {
        args.push(a.as_ref());
        cur = f;
    }
    args.reverse();
    (cur, args)
}

/// One parameter position of the head's telescope, as filled.
enum Slot {
    /// An implicit (or instance) argument: the metavariable or instance inserted for it.
    Implicit(Expr),
    /// The `i`-th explicit argument, and the placeholder metavariable used while propagating.
    Explicit(usize, Expr),
}

/// `expr` (an application) elaborated against `expected`, the expected type first; `None` when
/// the spine does not have the shape this handles (see the module documentation).
pub(super) fn elaborate_app_with_expected(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
    expected: &Expr,
) -> Option<Result<Expr, ElabError>> {
    let (head, args) = surface_spine(expr);
    if args.is_empty() || matches!(head.value, SurfaceExpr::App(..)) {
        return None;
    }
    let head_expr = match elaborate_expr(ctx, head) {
        Ok(e) => e,
        Err(e) => return Some(Err(e)),
    };
    let mut ty = spine_type(ctx, &head_expr)?;
    // Walk the telescope once with placeholders for the explicit arguments.
    let mut slots = Vec::new();
    let mut explicit_seen = 0usize;
    while explicit_seen < args.len() {
        let Expr::Pi(bi, _, dom, cod) = &ty else {
            return None;
        };
        let value = match bi {
            BinderInfo::Implicit | BinderInfo::StrictImplicit => {
                let (_id, meta) = ctx.fresh_meta(dom.as_ref().clone());
                slots.push(Slot::Implicit(meta.clone()));
                meta
            }
            BinderInfo::InstImplicit => {
                let inst = try_synthesize_or_meta(ctx, dom);
                slots.push(Slot::Implicit(inst.clone()));
                inst
            }
            BinderInfo::Default => {
                let (_id, placeholder) = ctx.fresh_meta(dom.as_ref().clone());
                slots.push(Slot::Explicit(explicit_seen, placeholder.clone()));
                explicit_seen += 1;
                placeholder
            }
        };
        ty = instantiate(cod, &value);
    }
    // Propagate: only when the result type does not mention an explicit argument.
    let mentions_explicit = slots.iter().any(|s| match s {
        Slot::Explicit(_, placeholder) => contains(&ty, placeholder),
        Slot::Implicit(_) => false,
    });
    if !mentions_explicit {
        unify_into_context(ctx, &ty, expected);
    }
    // Elaborate the arguments against their parameter types, building the application.
    let mut fun = head_expr;
    for slot in slots {
        match slot {
            Slot::Implicit(value) => {
                fun = Expr::App(Node::new(fun), Node::new(value));
            }
            Slot::Explicit(i, _) => {
                let arg = args[i];
                let param_ty = match spine_type(ctx, &fun) {
                    Some(Expr::Pi(_, _, dom, _)) => {
                        Some(head_beta(&instantiate_solved_metas(ctx, &dom)))
                    }
                    _ => None,
                };
                let elaborated = match &param_ty {
                    Some(dom) if !has_unsolved_meta(dom) => {
                        elaborate_with_expected_type(ctx, arg, dom)
                    }
                    _ => elaborate_expr(ctx, arg),
                };
                let mut arg_expr = match elaborated {
                    Ok(e) => e,
                    Err(e) => return Some(Err(e)),
                };
                if is_bare_reference(&arg_expr) {
                    arg_expr = match insert_implicit_args(ctx, arg_expr) {
                        Ok(e) => e,
                        Err(e) => return Some(Err(e)),
                    };
                }
                unify_argument(ctx, &fun, &arg_expr);
                if let Err(e) = super::mismatch::ensure_argument(ctx, &fun, &arg_expr, &arg.span) {
                    return Some(Err(e));
                }
                fun = Expr::App(Node::new(fun), Node::new(arg_expr));
            }
        }
    }
    unify_into_context(
        ctx,
        &spine_type(ctx, &fun).unwrap_or_else(|| expected.clone()),
        expected,
    );
    Some(Ok(fun))
}

/// `e` with the beta-redexes at its head reduced (`(fun m => m = n) n` becomes `n = n`).
fn head_beta(e: &Expr) -> Expr {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref().clone());
        cur = f;
    }
    args.reverse();
    let mut head = cur.clone();
    let mut rest = args.into_iter();
    while let (Expr::Lam(_, _, _, body), Some(arg)) = (&head, rest.as_slice().first()) {
        head = instantiate(body, arg);
        rest.next();
    }
    rest.fold(head, |f, a| Expr::App(Node::new(f), Node::new(a)))
}

/// Whether `needle` occurs in `e`.
fn contains(e: &Expr, needle: &Expr) -> bool {
    if e == needle {
        return true;
    }
    match e {
        Expr::App(f, a) => contains(f, needle) || contains(a, needle),
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => contains(t, needle) || contains(b, needle),
        Expr::Let(_, t, v, b) => contains(t, needle) || contains(v, needle) || contains(b, needle),
        Expr::Proj(_, _, x) => contains(x, needle),
        _ => false,
    }
}
