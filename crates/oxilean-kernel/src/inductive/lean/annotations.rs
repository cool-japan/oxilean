//! Two term transformations of Lean's recursor construction (decision G11.c).
//!
//! * [`consume_type_annotations`]: Lean `Expr.consumeTypeAnnotations`
//!   (`Lean/Expr.lean:1780-1787`, exported as `lean_expr_consume_type_annotations`
//!   and called by the kernel's `consume_type_annotations`, `src/kernel/expr.cpp:318-320`),
//!   applied by `add_inductive_fn::mk_local_decl` and `mk_local_decl_for`
//!   (`src/kernel/inductive.cpp:209-216`) to every binder type of the terms
//!   it builds.
//! * [`infer_implicit`]: Lean `infer_implicit(t, strict)`
//!   (`src/kernel/expr.cpp:439-459`) with `has_loose_bvars_in_domain`
//!   (`:324-342`), applied to every recursor type (`inductive.cpp:798`).

use super::terms::has_loose_bvar;
use crate::{BinderInfo, Expr, Name, Node};

/// Lean `Expr.consumeTypeAnnotations` (`Lean/Expr.lean:1780-1787`): strip
/// `outParam a`, `semiOutParam a`, `optParam a b` and `autoParam a b` at the
/// head, repeatedly. Nested annotations stay; metadata is not looked through.
#[must_use]
pub fn consume_type_annotations(e: &Expr) -> Expr {
    let mut cur = e;
    loop {
        let next = match cur {
            Expr::App(f, a) => match &**f {
                Expr::Const(c, _) if is_name(c, "outParam") || is_name(c, "semiOutParam") => {
                    Some(&**a)
                }
                Expr::App(g, inner) => match &**g {
                    Expr::Const(c, _) if is_name(c, "optParam") || is_name(c, "autoParam") => {
                        Some(&**inner)
                    }
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        match next {
            Some(n) => cur = n,
            None => return cur.clone(),
        }
    }
}

/// Whether `n` is the one-component name `s` (Lean's ``` ``outParam ``` etc.).
fn is_name(n: &Name, s: &str) -> bool {
    *n == Name::str(s)
}

/// Lean `has_loose_bvars_in_domain(b, vidx, strict)` (`src/kernel/expr.cpp:324-342`).
fn has_loose_bvars_in_domain(b: &Expr, vidx: u32, strict: bool) -> bool {
    match b {
        Expr::Pi(bi, _, d, body) => {
            if has_loose_bvar(d, vidx) {
                if *bi == BinderInfo::Default {
                    return true;
                } else if has_loose_bvars_in_domain(body, 0, strict) {
                    // "Transitivity": vidx occurs in the current implicit
                    // argument, so the current argument is searched for in
                    // the body.
                    return true;
                }
            }
            has_loose_bvars_in_domain(body, vidx + 1, strict)
        }
        other => !strict && has_loose_bvar(other, vidx),
    }
}

/// Lean `infer_implicit(t, num_params, strict)` (`src/kernel/expr.cpp:439-454`):
/// the first `num_params` binders of the Pi type `t`, innermost first, become
/// implicit when explicit and their variable occurs in the domain of a later
/// explicit binder (see `has_loose_bvars_in_domain`).
#[must_use]
pub fn infer_implicit_n(t: &Expr, num_params: u32, strict: bool) -> Expr {
    if num_params == 0 {
        return t.clone();
    }
    match t {
        Expr::Pi(bi, name, d, body) => {
            let new_body = infer_implicit_n(body, num_params - 1, strict);
            let new_bi = if *bi != BinderInfo::Default {
                // Already marked as implicit.
                *bi
            } else if has_loose_bvars_in_domain(&new_body, 0, strict) {
                BinderInfo::Implicit
            } else {
                *bi
            };
            Expr::Pi(new_bi, name.clone(), d.clone(), Node::new(new_body))
        }
        _ => t.clone(),
    }
}

/// Lean `infer_implicit(t, strict)` (`src/kernel/expr.cpp:456-458`): over
/// every binder.
#[must_use]
pub fn infer_implicit(t: &Expr, strict: bool) -> Expr {
    infer_implicit_n(t, u32::MAX, strict)
}
