//! `e.f` and `e.i` on a term `e` whose type is known, as Lean resolves them
//! (`Lean.Elab.App`, `resolveLValAux`):
//! - the type of `e` (reduced to weak head normal form when needed) is an application of a
//!   structure-like inductive `S` (one constructor, no indices): `e.i` (`i` from 1) is its `i`-th
//!   field and `e.f` its field `f`, both as the projection function `S.f` applied to the type's
//!   parameters and `e` (`h.2` on `h : p ∧ q` is `@And.right p q h`), or, without a projection
//!   function in the environment, as the kernel projection;
//! - otherwise `e.f` is generalized field notation: the function `S.f` with `e` as its first
//!   explicit argument whose type is an application of `S`, the implicit arguments before it
//!   metavariables (solved by unifying that argument's type with the type of `e`).
//!
//! Where nothing resolves, [`super::functions`] keeps its own reading.

use super::app_unify::{spine_type, unify_into_context};
use super::binders::instantiate_solved_metas;
use crate::context::ElabContext;
use oxilean_kernel::{instantiate, BinderInfo, Expr, LocalDecl, Name, Node, TypeChecker};

fn spine(e: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref());
        cur = f.as_ref();
    }
    args.reverse();
    (cur, args)
}

/// `e` in weak head normal form in the context's locals.
pub(crate) fn whnf_in(ctx: &ElabContext, e: &Expr) -> Expr {
    let mut tc = TypeChecker::new(ctx.env());
    for entry in ctx.locals() {
        tc.push_local(LocalDecl {
            fvar: entry.fvar,
            name: entry.name.clone(),
            ty: entry.ty.clone(),
            val: entry.val.clone(),
        });
    }
    tc.whnf(e)
}

/// The constant named `full` (as one string component or as a chain), if the environment has it.
fn constant(ctx: &ElabContext, full: &str) -> Option<Name> {
    [Name::str(full), Name::from_str(full)]
        .into_iter()
        .find(|n| ctx.env().get(n).is_some() || ctx.env().find(n).is_some())
}

/// The type of `e`, when the elaborator can compute it.
fn type_of(ctx: &ElabContext, e: &Expr) -> Option<Expr> {
    if let Some(t) = spine_type(ctx, e) {
        return Some(t);
    }
    let mut tc = TypeChecker::new(ctx.env());
    for entry in ctx.locals() {
        tc.push_local(LocalDecl {
            fvar: entry.fvar,
            name: entry.name.clone(),
            ty: entry.ty.clone(),
            val: entry.val.clone(),
        });
    }
    tc.infer_type(e).ok()
}

/// `e.field` resolved as described in the module documentation.
pub(crate) fn resolve_field(ctx: &mut ElabContext, e: &Expr, field: &str) -> Option<Expr> {
    let ty = instantiate_solved_metas(ctx, &type_of(ctx, e)?);
    let ty = match spine(&ty).0 {
        Expr::Const(n, _) if ctx.env().get_inductive_val(n).is_some() => ty,
        _ => whnf_in(ctx, &ty),
    };
    let (head, args) = spine(&ty);
    let Expr::Const(type_name, levels) = head else {
        return None;
    };
    let type_name = type_name.clone();
    let levels = levels.clone();
    let structure = ctx
        .env()
        .get_inductive_val(&type_name)
        .filter(|iv| iv.ctors.len() == 1 && iv.num_indices == 0)
        .map(|iv| (iv.ctors[0].clone(), iv.num_params as usize));
    if let Some((ctor, num_params)) = structure {
        let mut cty = ctx.env().instantiate_const_type(&ctor, &levels)?;
        for p in args.iter().take(num_params) {
            let Expr::Pi(_, _, _, body) = cty else {
                return None;
            };
            cty = instantiate(&body, p);
        }
        let mut names = Vec::new();
        while let Expr::Pi(_, n, _, body) = cty {
            names.push(n.to_string());
            cty = (*body).clone();
        }
        let index = match field.parse::<usize>() {
            Ok(i) if i >= 1 && i <= names.len() => Some(i - 1),
            Ok(_) => None,
            Err(_) => names.iter().position(|n| n == field),
        };
        if let Some(index) = index {
            let proj = constant(ctx, &format!("{type_name}.{}", names[index]));
            return Some(match proj {
                Some(f) => {
                    let mut term = Expr::Const(f, Vec::new());
                    for p in args.iter().take(num_params) {
                        term = Expr::App(Node::new(term), Node::new((*p).clone()));
                    }
                    Expr::App(Node::new(term), Node::new(e.clone()))
                }
                None => Expr::Proj(type_name, index as u32, Node::new(e.clone())),
            });
        }
    }
    // Generalized field notation.
    let f = constant(ctx, &format!("{type_name}.{field}"))?;
    let mut fty = ctx.env().instantiate_const_type(&f, &[])?;
    let mut term = Expr::Const(f, Vec::new());
    loop {
        let Expr::Pi(bi, _, dom, body) = fty.clone() else {
            return None;
        };
        let is_self = matches!(spine(&dom).0, Expr::Const(n, _) if *n == type_name);
        if bi == BinderInfo::Default && is_self {
            unify_into_context(ctx, &dom, &ty);
            term = Expr::App(Node::new(term), Node::new(e.clone()));
            return Some(instantiate_solved_metas(ctx, &term));
        }
        if bi == BinderInfo::Default {
            return None;
        }
        let (_, meta) = ctx.fresh_meta((*dom).clone());
        term = Expr::App(Node::new(term), Node::new(meta.clone()));
        fty = instantiate(&body, &meta);
    }
}
