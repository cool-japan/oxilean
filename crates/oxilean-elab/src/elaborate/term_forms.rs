//! Elaboration of the block terms that `oxilean_parse` keeps as
//! `SurfaceExpr::{MultiMatch, LamAlts, LetPattern, NestedAction, CalcFrom}`
//! and of the `do` items `BindTyped`, `BindPattern` and `LetPattern`.
//!
//! Each form is desugared into the forms the elaborator already handles
//! when the result is well-scoped without pattern compilation:
//!
//! - `fun x _ y => e` (variable patterns only) is a plain lambda;
//! - `fun | p => a | q => b` with one argument whose patterns bind no
//!   variables is `fun x => match x with | p => a | q => b`;
//! - `let (a, b) := v; e` / `have (a, b) := v; e` with variable components
//!   (nested tuples allowed) is `let a := v.1; let b := v.2; e`,
//!   and a pattern that is a single variable is a plain `let`;
//! - in a `do` block, `let x : T ← e` binds like `x ← e` with the binder
//!   type `T`, a destructuring item binds a fresh name and destructures it as
//!   above, and every nested action `(← e)` of an item is bound to a fresh
//!   name in front of that item (not looking into nested `do` blocks);
//! - `calc a; _ = b := p; …` chains its steps like `calc`.
//!
//! Everything else is an explicit [`ElabError::Unsupported`] naming the form
//! (multi-scrutinee or named matches, alternatives binding pattern
//! variables, anonymous-constructor destructuring, nested actions outside a
//! `do` block).

use crate::context::ElabContext;
use oxilean_kernel::Expr;
use oxilean_parse::{
    Binder, BinderKind, DoAction, LocalKeyword, Located, MatchAlt, MatchArm, Pattern, PatternLet,
    Span, SurfaceExpr,
};

use super::functions::elaborate_expr;
use super::types::ElabError;

/// Name of the argument a pattern-matching lambda introduces.
const LAMBDA_DISCR: &str = "x\u{271d}";
/// Prefix of the names that destructuring and nested actions introduce.
const LIFT_PREFIX: &str = "__do_lift_";

fn loc<T>(value: T, span: &Span) -> Located<T> {
    Located::new(value, span.clone())
}

fn unsupported(form: &str) -> ElabError {
    ElabError::not_elaborated(format!(
        "OxiLean does not elaborate {form} yet: it needs Lean's match compilation, which is not ported"
    ))
}

/// Whether a pattern binds no variable.
fn binds_nothing(pat: &Pattern) -> bool {
    match pat {
        Pattern::Wild | Pattern::Lit(_) => true,
        Pattern::Var(_) => false,
        Pattern::Ctor(_, args) | Pattern::Tuple(args) | Pattern::AnonCtor(args) => {
            args.iter().all(|a| binds_nothing(&a.value))
        }
        Pattern::Or(a, b) => binds_nothing(&a.value) && binds_nothing(&b.value),
        Pattern::Typed(inner, _) => binds_nothing(&inner.value),
    }
}

/// A pattern that is a variable or `_`, possibly with a type ascription,
/// as a lambda binder.
fn variable_binder(pat: &Pattern) -> Option<Binder> {
    let (name, ty) = match pat {
        Pattern::Var(n) => (n.clone(), None),
        Pattern::Wild => ("_".to_string(), None),
        Pattern::Typed(inner, ty) => match &inner.value {
            Pattern::Var(n) => (n.clone(), Some(ty.clone())),
            Pattern::Wild => ("_".to_string(), Some(ty.clone())),
            _ => return None,
        },
        _ => return None,
    };
    Some(Binder {
        name,
        ty,
        info: BinderKind::Default,
    })
}

/// Elaborate `fun | alts` (and pattern-binder lambdas).
pub(super) fn elaborate_lam_alts(
    ctx: &mut ElabContext,
    alts: &[MatchAlt],
    span: &Span,
) -> Result<Expr, ElabError> {
    if let [alt] = alts {
        if let [row] = alt.rows.as_slice() {
            let binders: Option<Vec<Binder>> =
                row.iter().map(|p| variable_binder(&p.value)).collect();
            if let Some(binders) = binders {
                let lam = SurfaceExpr::Lam(binders, Box::new(alt.rhs.clone()));
                return elaborate_expr(ctx, &loc(lam, span));
            }
        }
    }
    let one_argument = alts.iter().all(|a| a.arity() == 1);
    let no_bindings = alts
        .iter()
        .flat_map(|a| a.rows.iter().flatten())
        .all(|p| binds_nothing(&p.value));
    if !(one_argument && no_bindings) {
        return Err(unsupported(
            "a pattern-matching `fun` whose alternatives bind pattern variables or take several arguments",
        ));
    }
    let arms = alts
        .iter()
        .map(|alt| {
            let mut pats = alt.rows.iter().flatten().cloned();
            let first = pats
                .next()
                .unwrap_or_else(|| loc(Pattern::Wild, &alt.rhs.span));
            let pattern = pats.fold(first, |acc, next| {
                let span = acc.span.merge(&next.span);
                Located::new(Pattern::Or(Box::new(acc), Box::new(next)), span)
            });
            MatchArm {
                pattern,
                guard: None,
                rhs: alt.rhs.clone(),
            }
        })
        .collect();
    let discr = loc(SurfaceExpr::Var(LAMBDA_DISCR.to_string()), span);
    let body = loc(SurfaceExpr::Match(Box::new(discr), arms), span);
    let binder = Binder {
        name: LAMBDA_DISCR.to_string(),
        ty: None,
        info: BinderKind::Default,
    };
    elaborate_expr(
        ctx,
        &loc(SurfaceExpr::Lam(vec![binder], Box::new(body)), span),
    )
}

/// Push `let name := proj value` bindings for the components of `pat`
/// (outermost first) onto `out`; `Err` if the pattern is not built from
/// variables, wildcards and tuples.
fn destructure(
    pat: &Pattern,
    value: Located<SurfaceExpr>,
    out: &mut Vec<(String, Located<SurfaceExpr>)>,
) -> Result<(), ElabError> {
    match pat {
        Pattern::Var(name) => {
            out.push((name.clone(), value));
            Ok(())
        }
        Pattern::Wild => Ok(()),
        Pattern::Typed(inner, ty) => {
            let span = value.span.clone();
            let ascribed = loc(SurfaceExpr::Ann(Box::new(value), ty.clone()), &span);
            destructure(&inner.value, ascribed, out)
        }
        Pattern::Tuple(_) => match pat.desugar_tuple() {
            Some(desugared) => destructure(&desugared.value, value, out),
            None => Err(unsupported("a malformed tuple pattern")),
        },
        Pattern::Ctor(name, args) if name == "Prod.mk" && args.len() == 2 => {
            let proj = |field: &str, v: &Located<SurfaceExpr>| {
                loc(SurfaceExpr::Proj(Box::new(v.clone()), field.to_string()), &v.span)
            };
            destructure(&args[0].value, proj("1", &value), out)?;
            destructure(&args[1].value, proj("2", &value), out)
        }
        Pattern::Ctor(name, args) if name == "Unit.unit" && args.is_empty() => Ok(()),
        Pattern::AnonCtor(_) => Err(unsupported(
            "a destructuring `let`/`have` with an anonymous constructor pattern `\u{27e8}...\u{27e9}`",
        )),
        _ => Err(unsupported(
            "a destructuring `let`/`have` whose pattern is not built from variables and tuples",
        )),
    }
}

/// Chain `let`s for the components, ending in `body`.
fn let_chain(
    bindings: Vec<(String, Located<SurfaceExpr>)>,
    body: Located<SurfaceExpr>,
) -> Located<SurfaceExpr> {
    bindings.into_iter().rev().fold(body, |acc, (name, val)| {
        let span = val.span.merge(&acc.span);
        Located::new(
            SurfaceExpr::Let(name, None, Box::new(val), Box::new(acc)),
            span,
        )
    })
}

/// The value of a destructuring binding, with its type annotation.
fn annotated(
    val: &Located<SurfaceExpr>,
    ty: Option<&Located<SurfaceExpr>>,
) -> Located<SurfaceExpr> {
    match ty {
        Some(ty) => loc(
            SurfaceExpr::Ann(Box::new(val.clone()), Box::new(ty.clone())),
            &val.span,
        ),
        None => val.clone(),
    }
}

/// Elaborate `let ⟨…⟩ := v in body` / `have ⟨…⟩ := v; body`.
pub(super) fn elaborate_let_pattern(
    ctx: &mut ElabContext,
    binding: &PatternLet,
) -> Result<Expr, ElabError> {
    let value = annotated(&binding.val, binding.ty.as_ref());
    let mut bindings = Vec::new();
    match &binding.pattern.value {
        Pattern::Var(_) | Pattern::Wild => {
            destructure(&binding.pattern.value, value, &mut bindings)?
        }
        _ => {
            let tmp = format!("{LIFT_PREFIX}{}", binding.pattern.span.start);
            let tmp_var = loc(SurfaceExpr::Var(tmp.clone()), &binding.val.span);
            bindings.push((tmp, value));
            destructure(&binding.pattern.value, tmp_var, &mut bindings)?;
        }
    }
    if bindings.is_empty() && binding.keyword == LocalKeyword::Have {
        return elaborate_expr(ctx, &binding.body);
    }
    elaborate_expr(ctx, &let_chain(bindings, binding.body.clone()))
}

/// Replace every nested action `(← e)` in `expr` (not inside a nested `do`)
/// by a fresh variable, pushing `fresh ← e` onto `out` (innermost first).
fn lift_nested_actions(
    expr: &mut Located<SurfaceExpr>,
    counter: &mut usize,
    out: &mut Vec<DoAction>,
) {
    if matches!(expr.value, SurfaceExpr::Do(_)) {
        return;
    }
    for child in expr.value.children_mut() {
        lift_nested_actions(child, counter, out);
    }
    if let SurfaceExpr::NestedAction(action) = &expr.value {
        let name = format!("{LIFT_PREFIX}{}", *counter);
        *counter += 1;
        out.push(DoAction::Bind(name.clone(), (**action).clone()));
        expr.value = SurfaceExpr::Var(name);
    }
}

/// Rewrite the items of a `do` block into `Let`, `LetTyped`, `Bind`,
/// `BindTyped`, `Expr` and `Return` items.
pub(super) fn desugar_do_items(actions: &[DoAction]) -> Result<Vec<DoAction>, ElabError> {
    let mut out = Vec::with_capacity(actions.len());
    let mut counter = 0usize;
    for action in actions {
        let mut action = action.clone();
        for e in action.exprs_mut() {
            lift_nested_actions(e, &mut counter, &mut out);
        }
        let (is_bind, pat, ty, e) = match action {
            DoAction::BindPattern(pat, ty, e) => (true, pat, ty, e),
            DoAction::LetPattern(pat, ty, e) => (false, pat, ty, e),
            other => {
                out.push(other);
                continue;
            }
        };
        // The annotation is the type of the bound value: for `←` that is
        // the binder type, for `:=` the type of the value.
        let bind_item = |name: String, e: Located<SurfaceExpr>| match &ty {
            Some(ty) => DoAction::BindTyped(name, ty.clone(), e),
            None => DoAction::Bind(name, e),
        };
        let mut bindings = Vec::new();
        if let Pattern::Var(_) | Pattern::Wild = pat.value {
            if is_bind {
                let name = match &pat.value {
                    Pattern::Var(n) => n.clone(),
                    _ => "_".to_string(),
                };
                out.push(bind_item(name, e));
                continue;
            }
            destructure(&pat.value, annotated(&e, ty.as_ref()), &mut bindings)?;
        } else {
            let tmp = format!("{LIFT_PREFIX}{counter}");
            counter += 1;
            let tmp_var = loc(SurfaceExpr::Var(tmp.clone()), &e.span);
            if is_bind {
                out.push(bind_item(tmp, e));
            } else {
                out.push(DoAction::Let(tmp, annotated(&e, ty.as_ref())));
            }
            destructure(&pat.value, tmp_var, &mut bindings)?;
        }
        out.extend(
            bindings
                .into_iter()
                .map(|(name, val)| DoAction::Let(name, val)),
        );
    }
    Ok(out)
}

/// Elaborate a block term (`SurfaceExpr::is_block_term`).
pub(super) fn elaborate_block_term(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    record_patterns(ctx, &expr.value);
    match &expr.value {
        SurfaceExpr::LamAlts(alts) => elaborate_lam_alts(ctx, alts, &expr.span),
        SurfaceExpr::LetPattern(binding) => elaborate_let_pattern(ctx, binding),
        SurfaceExpr::CalcFrom(_, steps) => super::functions::elaborate_calc(ctx, steps),
        SurfaceExpr::MultiMatch(m) => Err(unsupported(if m.scrutinees.len() > 1 {
            "a `match` with several scrutinees"
        } else if m.motive.is_some() {
            "a `match` with a `(motive := ...)` clause"
        } else {
            "a `match` with a named scrutinee `h : e`"
        })),
        // Lean rejects it too ("invalid use of `(<- ...)`, must be nested inside a 'do'
        // expression"): the user's error.
        SurfaceExpr::NestedAction(_) => Err(ElabError::could_not_check(
            "invalid use of `(\u{2190} ...)`, must be nested inside a 'do' expression".to_string(),
        )),
        _ => elaborate_expr(ctx, expr),
    }
}

/// Records the pattern variables of a block term whose patterns are not plain binders (see
/// [`super::term_info::record_pattern_binders`]): those of a pattern-matching `fun` or `match`,
/// and of a destructuring `let`.
fn record_patterns(ctx: &mut ElabContext, e: &SurfaceExpr) {
    let patterns: Vec<&Located<Pattern>> = match e {
        SurfaceExpr::LamAlts(alts) => {
            let plain = alts.len() == 1
                && alts.iter().all(|a| {
                    a.rows
                        .iter()
                        .flatten()
                        .all(|p| variable_binder(&p.value).is_some())
                });
            if plain {
                return;
            }
            alts.iter().flat_map(|a| a.rows.iter().flatten()).collect()
        }
        SurfaceExpr::MultiMatch(m) => m
            .alts
            .iter()
            .flat_map(|a| a.rows.iter().flatten())
            .collect(),
        SurfaceExpr::LetPattern(binding) => {
            if variable_binder(&binding.pattern.value).is_some() {
                return;
            }
            vec![&binding.pattern]
        }
        _ => return,
    };
    super::term_info::record_pattern_binders(ctx, &patterns);
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_kernel::{Environment, Name};
    use oxilean_parse::{Lexer, Parser};

    fn parse(src: &str) -> Located<SurfaceExpr> {
        let mut parser = Parser::new(Lexer::new(src).tokenize());
        match parser.parse_expr() {
            Ok(e) => e,
            Err(e) => panic!("`{src}` must parse: {e}"),
        }
    }

    /// Elaborate `src` with the given names in scope (all of type `Nat`).
    fn elab(src: &str, locals: &[&str]) -> Result<Expr, ElabError> {
        let env = Environment::new();
        let mut ctx = ElabContext::new(&env);
        for name in locals {
            ctx.push_local(
                Name::str(*name),
                Expr::Const(Name::str("Nat"), vec![]),
                None,
            );
        }
        elaborate_expr(&mut ctx, &parse(src))
    }

    fn assert_unsupported(src: &str, locals: &[&str], form: &str) {
        match elab(src, locals) {
            Err(ElabError::Limit(crate::verdict::Limit { what: msg, .. })) => {
                assert!(
                    msg.contains(form),
                    "`{src}`: message `{msg}` must name `{form}`"
                )
            }
            other => panic!("`{src}` must be rejected naming `{form}`, got {other:?}"),
        }
    }

    fn contains_const(e: &Expr, name: &str) -> bool {
        format!("{e:?}").contains(name)
    }

    #[test]
    fn variable_pattern_lambda_is_a_plain_lambda() {
        let e = elab("fun | x, _ => x", &[]).expect("elaborates");
        assert!(matches!(e, Expr::Lam(..)));
    }

    #[test]
    fn literal_alternatives_become_a_match() {
        let e = elab("fun | 0 => a | _ => b", &["a", "b"]).expect("elaborates");
        assert!(matches!(e, Expr::Lam(..)));
    }

    #[test]
    fn alternatives_binding_variables_are_reported() {
        assert_unsupported(
            "fun | 0 => a | n + 1 => n",
            &["a"],
            "pattern-matching `fun`",
        );
        assert_unsupported(
            "fun \u{27e8}l, s\u{27e9} => l",
            &[],
            "pattern-matching `fun`",
        );
    }

    #[test]
    fn tuple_let_destructures_with_projections() {
        let e = elab("let (a, b) := p in a", &["p"]).expect("elaborates");
        assert!(contains_const(&e, "Proj"));
        let e = elab("have (a, _) := p; a", &["p"]).expect("elaborates");
        assert!(contains_const(&e, "Proj"));
    }

    #[test]
    fn anonymous_constructor_let_is_reported() {
        assert_unsupported(
            "let \u{27e8}a, b\u{27e9} := p in a",
            &["p"],
            "anonymous constructor",
        );
    }

    #[test]
    fn multi_matches_are_reported() {
        assert_unsupported(
            "match a, b with | x, y => x",
            &["a", "b"],
            "several scrutinees",
        );
        assert_unsupported("match h : a with | x => x", &["a"], "named scrutinee");
        assert_unsupported(
            "match (motive := Nat) a with | x => x",
            &["a", "Nat"],
            "motive",
        );
    }

    #[test]
    fn nested_action_outside_do_is_reported() {
        assert_unsupported(
            "f (\u{2190} g)",
            &["f", "g"],
            "must be nested inside a 'do'",
        );
    }

    #[test]
    fn nested_actions_and_destructuring_in_do_are_bound() {
        let e = elab(
            "do { let (a, b) \u{2190} m; let y : Nat \u{2190} m; f (\u{2190} g) a }",
            &["m", "f", "g", "Nat"],
        )
        .expect("elaborates");
        assert!(contains_const(&e, "Bind.bind"));
        assert!(contains_const(&e, "Proj"));
    }

    #[test]
    fn calc_from_chains_its_steps() {
        let (env, _) = crate::frontend::environment(crate::frontend::EnvSetup::Prelude);
        let mut ctx = ElabContext::new(&env);
        for name in ["a", "b", "c"] {
            ctx.push_local(Name::str(name), Expr::Const(Name::str("Nat"), vec![]), None);
        }
        for (name, ty) in [("p", "Eq a b"), ("q", "Eq b c")] {
            let ty = elaborate_expr(&mut ctx, &parse(ty)).expect("relation elaborates");
            ctx.push_local(Name::str(name), ty, None);
        }
        let e =
            elaborate_expr(&mut ctx, &parse("calc a = b := p\n  _ = c := q")).expect("elaborates");
        assert!(contains_const(&e, "Eq.trans"), "{e:?}");
    }

    #[test]
    fn desugared_do_items_use_only_basic_items() {
        let items = match parse("do { let \u{27e8}a\u{27e9} \u{2190} m; let (b, c) := n; c }").value
        {
            SurfaceExpr::Do(items) => items,
            other => panic!("expected do, got {other:?}"),
        };
        let err = desugar_do_items(&items).expect_err("anonymous constructor item is reported");
        assert!(matches!(err, ElabError::Limit(ref l) if l.what.contains("anonymous constructor")));
        let items = match parse("do { let (b, c) := n; c }").value {
            SurfaceExpr::Do(items) => items,
            other => panic!("expected do, got {other:?}"),
        };
        let out = desugar_do_items(&items).expect("desugars");
        assert!(out
            .iter()
            .all(|a| matches!(a, DoAction::Let(..) | DoAction::Expr(_))));
    }
}
