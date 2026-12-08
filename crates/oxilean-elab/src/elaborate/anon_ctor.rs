//! The anonymous constructor `⟨a, b, …⟩` against an expected type, as Lean elaborates it.
//!
//! The expected type (reduced to weak head normal form) must be an application of an inductive
//! type with exactly one constructor `C.mk`. The constructor is applied to the type's parameters
//! (taken from the expected type) and to one argument per explicit field, each elaborated against
//! its field type (the earlier fields substituted, so `⟨w, h⟩ : ∃ x, p x` checks `h : p w`); an
//! implicit field gets a metavariable. More arguments than explicit fields nest into the last
//! field (`⟨a, b, c⟩ : p ∧ q ∧ r` is `⟨a, ⟨b, c⟩⟩`); fewer is an error, as in Lean. The type of
//! the result is then unified with the expected type, which solves the metavariables the fields
//! left.

use super::app_unify::unify_into_context;
use super::binders::instantiate_solved_metas;
use super::functions::elaborate_with_expected_type;
use super::ElabError;
use crate::context::ElabContext;
use crate::unify::MVAR_OFFSET;
use oxilean_kernel::{beta_normalize, instantiate, BinderInfo, Expr, LocalDecl, Node, TypeChecker};
use oxilean_parse::{Located, Span, SurfaceExpr};

/// `e` in weak head normal form in the local context of `ctx`.
fn whnf_in(ctx: &ElabContext, e: &Expr) -> Expr {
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

/// The span from the start of `first` to the end of `last`.
fn covering(first: &Span, last: &Span) -> Span {
    Span::new(first.start, last.end, first.line, first.column)
}

/// `⟨fields⟩ : expected_ty`.
pub(crate) fn elaborate_anonymous_ctor_with_expected(
    ctx: &mut ElabContext,
    fields: &[Located<SurfaceExpr>],
    expected_ty: &Expr,
) -> Result<Expr, ElabError> {
    let expected = instantiate_solved_metas(ctx, expected_ty);
    let ety = match spine(&expected).0 {
        Expr::Const(..) => expected.clone(),
        Expr::FVar(f) if f.0 >= MVAR_OFFSET => {
            return Err(ElabError::could_not_check(
                "invalid constructor ⟨...⟩, expected type must be known".to_string(),
            ))
        }
        _ => whnf_in(ctx, &expected),
    };
    let ety = match spine(&ety).0 {
        Expr::Const(name, _) if ctx.env().get_inductive_val(name).is_some() => ety,
        _ => whnf_in(ctx, &ety),
    };
    let (head, type_args) = spine(&ety);
    let not_structure = || {
        ElabError::could_not_check(
            "invalid constructor ⟨...⟩, expected type must be an inductive type with only one constructor"
                .to_string(),
        )
    };
    let Expr::Const(type_name, levels) = head else {
        return Err(not_structure());
    };
    let ival = ctx
        .env()
        .get_inductive_val(type_name)
        .ok_or_else(not_structure)?;
    let [ctor] = ival.ctors.as_slice() else {
        return Err(not_structure());
    };
    let ctor = ctor.clone();
    let num_params = ival.num_params as usize;
    let levels = levels.clone();
    let mut cur = ctx
        .env()
        .instantiate_const_type(&ctor, &levels)
        .ok_or_else(|| ElabError::could_not_check(format!("unknown constructor '{ctor}'")))?;
    let mut term = Expr::Const(ctor.clone(), levels);
    for param in type_args.iter().take(num_params) {
        let Expr::Pi(_, _, _, body) = cur else {
            return Err(not_structure());
        };
        cur = instantiate(&body, param);
        term = Expr::App(Node::new(term), Node::new((*param).clone()));
    }
    // The explicit fields, in order.
    let mut explicit = 0usize;
    {
        let mut t = cur.clone();
        while let Expr::Pi(bi, _, _, body) = t {
            if bi == BinderInfo::Default {
                explicit += 1;
            }
            t = (*body).clone();
        }
    }
    if fields.len() < explicit {
        return Err(ElabError::could_not_check(format!(
            "invalid constructor ⟨...⟩, insufficient number of arguments, constructs '{ctor}' has #{explicit} explicit fields, but only #{} provided",
            fields.len()
        )));
    }
    // More arguments than fields: the rest nest into the last field.
    let mut args: Vec<Located<SurfaceExpr>> = Vec::with_capacity(explicit);
    if fields.len() > explicit && explicit > 0 {
        args.extend(fields[..explicit - 1].iter().cloned());
        let rest = &fields[explicit - 1..];
        let span = match (rest.first(), rest.last()) {
            (Some(a), Some(b)) => covering(&a.span, &b.span),
            _ => Span::new(0, 0, 0, 0),
        };
        args.push(Located {
            value: SurfaceExpr::AnonymousCtor(rest.to_vec()),
            span,
        });
    } else if fields.len() > explicit {
        return Err(ElabError::could_not_check(format!(
            "invalid constructor ⟨...⟩, too many arguments, '{ctor}' has no explicit fields"
        )));
    } else {
        args.extend(fields.iter().cloned());
    }
    let mut next = args.iter();
    while let Expr::Pi(bi, _, dom, body) = cur.clone() {
        let dom = beta_normalize(&instantiate_solved_metas(ctx, &dom));
        let value = if bi == BinderInfo::Default {
            match next.next() {
                Some(arg) => {
                    let value = elaborate_with_expected_type(ctx, arg, &dom)?;
                    super::mismatch::ensure_argument(ctx, &term, &value, &arg.span)?;
                    value
                }
                None => break,
            }
        } else {
            ctx.fresh_meta(dom.clone()).1
        };
        term = Expr::App(Node::new(term), Node::new(value.clone()));
        cur = instantiate(&body, &value);
    }
    unify_into_context(ctx, &cur, &ety);
    Ok(instantiate_solved_metas(ctx, &term))
}
