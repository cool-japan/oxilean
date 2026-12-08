//! Universe levels of the constants a declaration uses.
//!
//! The elaborator refers to a constant as `Const(name, [])`, without universe levels. The kernel
//! needs one level per universe parameter of the constant (`@Eq.{1} Nat a a`). Lean finds them
//! by unification while it elaborates; here they are read off the finished term: a parameter of
//! the constant whose domain is a sort (`{α : Sort u}`, `(α : Type u)`) is filled by a type, and
//! the type of that type (`Nat : Type`) fixes the level (`u := 1`).
//!
//! A level that no argument determines is left out (the constant keeps `[]`), and the kernel
//! reports the constant by name ("universe parameter count mismatch for …").

use crate::unify::MVAR_OFFSET;
use oxilean_kernel::expr_util::lift_loose_bvars;
use oxilean_kernel::{
    instantiate, instantiate_level_params, Environment, Expr, FVarId, Level, LevelView, Name, Node,
};
use std::collections::HashMap;

/// `term` (closed, metavariables substituted) with universe levels on every constant whose
/// levels its arguments determine.
pub(crate) fn infer_universe_levels(env: &Environment, term: &Expr) -> Expr {
    infer_universe_levels_in(env, term, &HashMap::new())
}

/// [`infer_universe_levels`] for a term with free variables (a term of a tactic, in a goal's
/// local context): `locals` gives their types.
pub(crate) fn infer_universe_levels_in(
    env: &Environment,
    term: &Expr,
    locals: &HashMap<FVarId, Expr>,
) -> Expr {
    let mut binders = Vec::new();
    walk(&Walk { env, locals }, term, &mut binders)
}

/// The environment and the types of the free variables.
struct Walk<'a> {
    env: &'a Environment,
    locals: &'a HashMap<FVarId, Expr>,
}

/// Rebuilds `e` under `binders` (the types of the enclosing binders, innermost last).
fn walk(w: &Walk<'_>, e: &Expr, binders: &mut Vec<Expr>) -> Expr {
    match e {
        Expr::App(..) => {
            let (head, args) = spine(e);
            let args: Vec<Expr> = args.iter().map(|a| walk(w, a, binders)).collect();
            let head = match head {
                Expr::Const(name, levels) if levels.is_empty() => {
                    match levels_from_arguments(w, name, &args, binders) {
                        Some(levels) => Expr::Const(name.clone(), levels),
                        None => head.clone(),
                    }
                }
                Expr::Const(..) => head.clone(),
                other => walk(w, other, binders),
            };
            args.into_iter()
                .fold(head, |f, a| Expr::App(Node::new(f), Node::new(a)))
        }
        Expr::Lam(bi, name, ty, body) => {
            let ty = walk(w, ty, binders);
            binders.push(ty.clone());
            let body = walk(w, body, binders);
            binders.pop();
            Expr::Lam(*bi, name.clone(), Node::new(ty), Node::new(body))
        }
        Expr::Pi(bi, name, ty, body) => {
            let ty = walk(w, ty, binders);
            binders.push(ty.clone());
            let body = walk(w, body, binders);
            binders.pop();
            Expr::Pi(*bi, name.clone(), Node::new(ty), Node::new(body))
        }
        Expr::Let(name, ty, val, body) => {
            let ty = walk(w, ty, binders);
            let val = walk(w, val, binders);
            binders.push(ty.clone());
            let body = walk(w, body, binders);
            binders.pop();
            Expr::Let(name.clone(), Node::new(ty), Node::new(val), Node::new(body))
        }
        Expr::Proj(name, idx, inner) => {
            Expr::Proj(name.clone(), *idx, Node::new(walk(w, inner, binders)))
        }
        _ => e.clone(),
    }
}

/// The head and the arguments of an application.
fn spine(e: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref());
        cur = f;
    }
    args.reverse();
    (cur, args)
}

/// The levels of constant `name` applied to `args`, when every universe parameter is fixed by
/// an argument.
fn levels_from_arguments(
    w: &Walk<'_>,
    name: &Name,
    args: &[Expr],
    binders: &[Expr],
) -> Option<Vec<Level>> {
    let info = w.env.find(name)?;
    let params = info.level_params().to_vec();
    if params.is_empty() {
        return None;
    }
    let mut fixed: HashMap<Name, Level> = HashMap::new();
    let mut ty = info.ty().clone();
    for arg in args {
        let Expr::Pi(_, _, dom, cod) = &ty else {
            break;
        };
        if let Expr::Sort(pattern) = dom.as_ref() {
            if let Some(Expr::Sort(actual)) = type_of(w, arg, binders) {
                match_level(pattern, &actual, &mut fixed);
            }
        }
        ty = instantiate(cod, arg);
    }
    params.iter().map(|p| fixed.get(p).cloned()).collect()
}

/// The type of `e` under `binders`, computed structurally (constants with their levels,
/// sorts, bound variables, applications), or `None`.
fn type_of(w: &Walk<'_>, e: &Expr, binders: &[Expr]) -> Option<Expr> {
    let env = w.env;
    match e {
        Expr::Sort(l) => Some(Expr::Sort(Level::succ(l.clone()))),
        Expr::BVar(i) => {
            let index = binders.len().checked_sub(1 + *i as usize)?;
            Some(lift_loose_bvars(binders.get(index)?, *i + 1, 0))
        }
        Expr::Const(name, levels) => {
            let info = env.find(name)?;
            let params = info.level_params();
            if params.is_empty() {
                Some(info.ty().clone())
            } else if levels.len() == params.len() {
                Some(instantiate_level_params(info.ty(), params, levels))
            } else {
                None
            }
        }
        Expr::FVar(fv) if fv.0 >= MVAR_OFFSET => None,
        Expr::FVar(fv) => w.locals.get(fv).cloned(),
        Expr::App(f, a) => match type_of(w, f, binders)? {
            Expr::Pi(_, _, _, cod) => Some(instantiate(&cod, a)),
            _ => None,
        },
        Expr::Pi(_, _, dom, body) => {
            // `(x : A) → B : Sort (imax u v)` where `A : Sort u`, `B : Sort v`.
            let Some(Expr::Sort(u)) = type_of(w, dom, binders) else {
                return None;
            };
            let mut inner = binders.to_vec();
            inner.push(dom.as_ref().clone());
            let Some(Expr::Sort(v)) = type_of(w, body, &inner) else {
                return None;
            };
            Some(Expr::Sort(Level::imax(u, v)))
        }
        _ => None,
    }
}

/// Matches the level `pattern` (in the constant's universe parameters) against `actual`,
/// recording each parameter it fixes. Returns whether they agree.
fn match_level(pattern: &Level, actual: &Level, fixed: &mut HashMap<Name, Level>) -> bool {
    match pattern.view() {
        LevelView::Param(p) => match fixed.get(p) {
            Some(known) => known == actual,
            None => {
                fixed.insert(p.clone(), actual.clone());
                true
            }
        },
        LevelView::Succ(inner) => match actual.view() {
            LevelView::Succ(actual_inner) => match_level(inner, actual_inner, fixed),
            _ => false,
        },
        LevelView::Zero => matches!(actual.view(), LevelView::Zero),
        // `max` / `imax` patterns do not fix a parameter by themselves.
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_kernel::BinderInfo;

    fn env() -> Environment {
        let mut env = Environment::new();
        if let Err(e) = oxilean_kernel::init_builtin_env(&mut env) {
            panic!("builtin env: {e}");
        }
        env
    }

    fn app(f: Expr, a: Expr) -> Expr {
        Expr::App(Node::new(f), Node::new(a))
    }

    fn c(name: &str) -> Expr {
        Expr::Const(Name::str(name), vec![])
    }

    #[test]
    fn eq_of_a_type_in_type_gets_level_one() {
        let env = env();
        // fun (a : Nat) => @Eq.refl Nat a
        let term = Expr::Lam(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(c("Nat")),
            Node::new(app(app(c("Eq.refl"), c("Nat")), Expr::BVar(0))),
        );
        let out = infer_universe_levels(&env, &term);
        let one = Level::succ(Level::zero());
        let expected = Expr::Lam(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(c("Nat")),
            Node::new(app(
                app(Expr::Const(Name::str("Eq.refl"), vec![one]), c("Nat")),
                Expr::BVar(0),
            )),
        );
        assert_eq!(out, expected);
    }

    #[test]
    fn type_u_parameter_is_matched_through_succ() {
        let env = env();
        // List Nat : List.{0}
        let out = infer_universe_levels(&env, &app(c("List"), c("Nat")));
        assert_eq!(
            out,
            app(
                Expr::Const(Name::str("List"), vec![Level::zero()]),
                c("Nat")
            )
        );
    }

    #[test]
    fn bound_type_variables_are_typed_from_their_binder() {
        let env = env();
        // fun (α : Type) (x : α) => @Eq.refl α x   — α : Type = Sort 1
        let ty1 = Expr::Sort(Level::succ(Level::zero()));
        let term = Expr::Lam(
            BinderInfo::Default,
            Name::str("α"),
            Node::new(ty1),
            Node::new(Expr::Lam(
                BinderInfo::Default,
                Name::str("x"),
                Node::new(Expr::BVar(0)),
                Node::new(app(app(c("Eq.refl"), Expr::BVar(1)), Expr::BVar(0))),
            )),
        );
        let out = infer_universe_levels(&env, &term);
        assert!(format!("{out:?}").contains("Succ"), "{out:?}");
    }

    #[test]
    fn undetermined_levels_are_left_for_the_kernel_to_name() {
        let env = env();
        assert_eq!(infer_universe_levels(&env, &c("Eq.refl")), c("Eq.refl"));
    }
}
