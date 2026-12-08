//! The elaborator-side mismatch of D4 (design of round 3): where Lean elaborates a term
//! against an expected type and the types cannot be unified, Lean reports the mismatch itself,
//! at the term. OxiLean does the same when [`crate::verdict::distinct::certify_distinct`]
//! holds; otherwise it goes on as before (the kernel may reject the term later, which is
//! OxiLean's named outcome, never the user's error).
//!
//! - [`ensure_argument`]: an explicit argument `a : A` of `f` whose parameter type is `B`:
//!   Lean's `throwAppTypeMismatch` (`Lean/Meta/Check.lean:255`), "Application type mismatch:
//!   The argument …" at the argument ("The last … argument" when the same term is an earlier
//!   argument of `f`). The application after "in the application" is OxiLean's printing
//!   (`And.intro hp hr` where Lean prints `⟨hp, hr⟩`): a stated difference of the printer.
//! - [`ensure_type`]: a term `e : A` against the expected type `B` (a body against the
//!   declared type, the body of a `fun` against the codomain): "Type mismatch" at the term.

use super::app_unify::spine_type;
use super::binders::{has_unsolved_meta, meta_solutions};
use super::levels::infer_universe_levels_in;
use super::types::ElabError;
use crate::context::ElabContext;
use crate::unify::unify_meta_aware;
use crate::unify::MVAR_OFFSET;
use crate::verdict::distinct::{certify_distinct, distinct_evidence, print_user, MismatchPlace};
use crate::verdict::UserError;
use oxilean_kernel::{instantiate, Expr, FVarId, LocalDecl, Node, TypeChecker};
use oxilean_parse::Span;
use std::collections::HashMap;

/// `e` with the solved metavariables of `ctx` replaced, as Lean's `instantiateMVars` does it: a
/// solved metavariable applied to arguments is beta-reduced with them (`?p a` with
/// `?p := fun n => P n` is `P a`); a redex the user wrote stays.
fn instantiate_beta(ctx: &ElabContext, e: &Expr) -> Expr {
    let solutions = meta_solutions(ctx);
    if solutions.is_empty() {
        return e.clone();
    }
    substitute(e, &solutions, 0)
}

/// [`instantiate_beta`] with the solutions `sol`; `depth` bounds a cyclic assignment.
fn substitute(e: &Expr, sol: &HashMap<u64, Expr>, depth: usize) -> Expr {
    let solved = |f: &FVarId| {
        (f.0 >= MVAR_OFFSET && depth < 64)
            .then(|| sol.get(&(f.0 - MVAR_OFFSET)))
            .flatten()
    };
    match e {
        Expr::FVar(f) => match solved(f) {
            Some(v) => substitute(v, sol, depth + 1),
            None => e.clone(),
        },
        Expr::App(..) => {
            let mut args = Vec::new();
            let mut head = e;
            while let Expr::App(f, a) = head {
                args.push(substitute(a, sol, depth));
                head = f;
            }
            args.reverse();
            let (mut head, beta) = match head {
                Expr::FVar(f) => match solved(f) {
                    Some(v) => (substitute(v, sol, depth + 1), true),
                    None => (head.clone(), false),
                },
                other => (substitute(other, sol, depth), false),
            };
            let mut rest = args.into_iter();
            if beta {
                while let Expr::Lam(_, _, _, body) = &head {
                    let Some(a) = rest.next() else { break };
                    head = instantiate(body, &a);
                }
            }
            rest.fold(head, |f, a| Expr::App(Node::new(f), Node::new(a)))
        }
        Expr::Lam(bi, n, ty, body) => Expr::Lam(
            *bi,
            n.clone(),
            Node::new(substitute(ty, sol, depth)),
            Node::new(substitute(body, sol, depth)),
        ),
        Expr::Pi(bi, n, ty, body) => Expr::Pi(
            *bi,
            n.clone(),
            Node::new(substitute(ty, sol, depth)),
            Node::new(substitute(body, sol, depth)),
        ),
        Expr::Let(n, ty, val, body) => Expr::Let(
            n.clone(),
            Node::new(substitute(ty, sol, depth)),
            Node::new(substitute(val, sol, depth)),
            Node::new(substitute(body, sol, depth)),
        ),
        Expr::Proj(s, i, x) => Expr::Proj(s.clone(), *i, Node::new(substitute(x, sol, depth))),
        _ => e.clone(),
    }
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

/// The type of `e`: computed structurally ([`spine_type`]), else by the kernel's checker when
/// `e` has no unsolved metavariable (a `fun` applied to an argument, `(fun h => h) hq`).
fn type_of(ctx: &ElabContext, e: &Expr) -> Option<Expr> {
    if let Some(ty) = spine_type(ctx, e) {
        return Some(ty);
    }
    let e = instantiate_beta(ctx, e);
    if has_unsolved_meta(&e) {
        return None;
    }
    let locals = local_types(ctx);
    let mut tc = checker(ctx, &locals);
    let ty = tc.infer_type(&leveled(ctx, &locals, &e)).ok()?;
    Some(match ty {
        Expr::Pi(..) => ty,
        other => tc.whnf(&other),
    })
}

/// The two types of a mismatch, with the metavariables solved so far, when both are known and
/// do not unify; `None` when there is no certain mismatch to look at.
fn mismatched(ctx: &ElabContext, given: Option<Expr>, expected: &Expr) -> Option<(Expr, Expr)> {
    let given = instantiate_beta(ctx, &given?);
    let expected = instantiate_beta(ctx, expected);
    if has_unsolved_meta(&given) || has_unsolved_meta(&expected) {
        return None;
    }
    let mut solutions = HashMap::new();
    if unify_meta_aware(&given, &expected, &mut solutions).is_ok() {
        return None;
    }
    Some((given, expected))
}

/// The types of the locals of `ctx` (with the metavariables solved so far).
fn local_types(ctx: &ElabContext) -> HashMap<FVarId, Expr> {
    ctx.locals()
        .iter()
        .map(|l| (l.fvar, instantiate_beta(ctx, &l.ty)))
        .collect()
}

/// `e` with the universe levels the kernel needs (the elaborator writes `Const(c, [])`; see
/// [`super::levels`]).
fn leveled(ctx: &ElabContext, locals: &HashMap<FVarId, Expr>, e: &Expr) -> Expr {
    infer_universe_levels_in(ctx.env(), &instantiate_beta(ctx, e), locals)
}

/// A kernel checker with the locals of `ctx`, their types and values with universe levels.
fn checker<'a>(ctx: &'a ElabContext<'_>, locals: &HashMap<FVarId, Expr>) -> TypeChecker<'a> {
    let mut tc = TypeChecker::new(ctx.env());
    for local in ctx.locals() {
        tc.push_local(LocalDecl {
            fvar: local.fvar,
            name: local.name.clone(),
            ty: leveled(ctx, locals, &local.ty),
            val: local.val.as_ref().map(|v| leveled(ctx, locals, v)),
        });
    }
    tc
}

/// `e` printed with the names of the locals of `ctx`.
fn show(ctx: &ElabContext, e: &Expr) -> String {
    let names: HashMap<FVarId, String> = ctx
        .locals()
        .iter()
        .map(|l| (l.fvar, l.name.to_string()))
        .collect();
    crate::tactic::trace::render::print_expr(ctx.env(), e, &names)
}

/// The certified error for a mismatch with message `message` that names `terms`, or `None`.
fn certified(
    ctx: &ElabContext,
    given: &Expr,
    expected: &Expr,
    terms: &[&Expr],
    message: String,
) -> Option<ElabError> {
    let printable = print_user(message.clone()).is_some();
    let locals = local_types(ctx);
    let mut tc = checker(ctx, &locals);
    let given = leveled(ctx, &locals, given);
    let expected = leveled(ctx, &locals, expected);
    let terms: Vec<Expr> = terms.iter().map(|t| leveled(ctx, &locals, t)).collect();
    let terms: Vec<&Expr> = terms.iter().collect();
    let evidence = distinct_evidence(&mut tc, &given, &expected, &terms, true, printable);
    let cert = certify_distinct(MismatchPlace::Expected, evidence).ok()?;
    Some(ElabError::User(UserError {
        cert,
        message,
        subject: None,
    }))
}

/// Lean's check of the explicit argument `arg` (written at `span`) of `fun` (`fun arg` is the
/// application being built): `Err` with "Application type mismatch" when the argument's type
/// is certainly distinct from the parameter's.
pub(crate) fn ensure_argument(
    ctx: &ElabContext,
    fun: &Expr,
    arg: &Expr,
    span: &Span,
) -> Result<(), ElabError> {
    let fun = instantiate_beta(ctx, fun);
    let arg = instantiate_beta(ctx, arg);
    let Some(Expr::Pi(_, _, dom, _)) = type_of(ctx, &fun) else {
        return Ok(());
    };
    // The domain with the earlier arguments substituted, beta-reduced at its head where an
    // argument landed in head position (Lean's `instantiateBetaRevRange`: `p w` with
    // `p := fun n => P n` is `P a`).
    let dom = head_beta(&dom);
    let Some((given, expected)) = mismatched(ctx, type_of(ctx, &arg), &dom) else {
        return Ok(());
    };
    // "The last … argument" when the same term is an earlier argument of `fun`.
    let mut earlier = false;
    let mut cur = &fun;
    while let Expr::App(f, a) = cur {
        earlier |= a.as_ref() == &arg;
        cur = f;
    }
    let shown_arg = show(ctx, &arg);
    let which = if earlier {
        format!("last\n  {shown_arg}\nargument ")
    } else {
        format!("argument\n  {shown_arg}\n")
    };
    let application = Expr::App(Node::new(fun.clone()), Node::new(arg.clone()));
    let message = format!(
        "Application type mismatch: The {which}has type\n  {}\nbut is expected to have type\n  {}\nin the application\n  {}",
        show(ctx, &given),
        show(ctx, &expected),
        show(ctx, &application)
    );
    match certified(ctx, &given, &expected, &[&fun, &arg], message) {
        Some(err) => {
            super::error_span::record_at(span, span, &err);
            Err(err)
        }
        None => Ok(()),
    }
}

/// Lean's check of the term `e` (written at `span`) against `expected`: `Err` with "Type
/// mismatch" when its type is certainly distinct from the expected one.
pub(crate) fn ensure_type(
    ctx: &ElabContext,
    e: &Expr,
    expected: &Expr,
    span: &Span,
) -> Result<(), ElabError> {
    let e = instantiate_beta(ctx, e);
    let Some((given, expected)) = mismatched(ctx, type_of(ctx, &e), expected) else {
        return Ok(());
    };
    let message = format!(
        "Type mismatch\n  {}\nhas type\n  {}\nbut is expected to have type\n  {}",
        show(ctx, &e),
        show(ctx, &given),
        show(ctx, &expected)
    );
    match certified(ctx, &given, &expected, &[&e], message) {
        Some(err) => {
            super::error_span::record_at(span, span, &err);
            Err(err)
        }
        None => Ok(()),
    }
}

/// Lean's `rfl` (or `Eq.refl`) written as a term against the expected type `a = b`: its type
/// `?x = ?x` does not unify with it when `a` and `b` are certainly distinct (rule list of
/// [`crate::verdict::distinct`], at the place where Lean only unifies), and Lean reports "Type
/// mismatch" at the term (recorded with real Lean: `theorem zw1 : (0 : Nat) = 1 := rfl`, at
/// `rfl`). The message names the two sides (Lean's own text prints the metavariables of `rfl`'s
/// type, `?m.6 = ?m.6`, which OxiLean does not number as Lean does).
pub(crate) fn ensure_rfl(
    ctx: &ElabContext,
    e: &Expr,
    expected: &Expr,
    span: &Span,
) -> Result<(), ElabError> {
    let e = instantiate_beta(ctx, e);
    let (head, args) = spine_of(&e);
    let is_refl = matches!(head, Expr::Const(n, _)
        if *n == oxilean_kernel::Name::str("rfl") || *n == oxilean_kernel::Name::str("Eq.refl"));
    if !is_refl || args.len() > 2 || args.iter().any(|a| !is_meta(a)) {
        return Ok(());
    }
    let expected = instantiate_beta(ctx, expected);
    let (eq, sides) = spine_of(&expected);
    let is_eq = matches!(eq, Expr::Const(n, _) if *n == oxilean_kernel::Name::str("Eq"));
    if !is_eq || sides.len() != 3 || has_unsolved_meta(&expected) {
        return Ok(());
    }
    let (a, b) = (sides[1], sides[2]);
    if unify_meta_aware(a, b, &mut HashMap::new()).is_ok() {
        return Ok(());
    }
    let message = format!(
        "Type mismatch\nThe left-hand side\n  {}\nis not definitionally equal to the right-hand \
         side\n  {}",
        show(ctx, a),
        show(ctx, b)
    );
    let printable = print_user(message.clone()).is_some();
    let locals = local_types(ctx);
    let mut tc = checker(ctx, &locals);
    let (la, lb) = (leveled(ctx, &locals, a), leveled(ctx, &locals, b));
    let evidence = distinct_evidence(&mut tc, &la, &lb, &[], true, printable);
    let Ok(cert) = certify_distinct(MismatchPlace::Unify, evidence) else {
        return Ok(());
    };
    let err = ElabError::User(UserError {
        cert,
        message,
        subject: None,
    });
    super::error_span::record_at(span, span, &err);
    Err(err)
}

/// The head of `e` and its arguments.
fn spine_of(e: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref());
        cur = f;
    }
    args.reverse();
    (cur, args)
}

/// Whether `e` is an unsolved metavariable.
fn is_meta(e: &Expr) -> bool {
    matches!(e, Expr::FVar(f) if f.0 >= MVAR_OFFSET)
}

/// Whether `err` is a certified mismatch of this module (it must not be retried on another
/// route, which would only hide Lean's error).
pub(crate) fn is_certified_mismatch(err: &ElabError) -> bool {
    err.cert_kind() == Some(crate::verdict::CertKind::DistinctTypes)
}

/// `v` elaborated against the declared type `ty` (a declaration's body): elaborated against it
/// when that works, else on its own (the route OxiLean had before), then checked by
/// [`ensure_type`]. A certified mismatch is never retried on the second route.
pub(crate) fn elaborate_body(
    ctx: &mut ElabContext,
    v: &oxilean_parse::Located<oxilean_parse::SurfaceExpr>,
    ty: &Expr,
) -> Result<Expr, ElabError> {
    let e = match super::functions::elaborate_with_expected_type(ctx, v, ty) {
        Ok(e) => e,
        Err(err) if is_certified_mismatch(&err) => return Err(err),
        Err(_) => super::functions::elaborate_expr(ctx, v)?,
    };
    ensure_rfl(ctx, &e, ty, &v.span)?;
    ensure_type(ctx, &e, ty, &v.span)?;
    Ok(e)
}
