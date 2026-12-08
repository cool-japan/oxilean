//! Auto-generated module
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use crate::context::ElabContext;
use oxilean_kernel::Node;
use oxilean_kernel::{BinderInfo, Expr, Level, Name};
use oxilean_parse::{Lexer, Located, Parser, SortKind, StringPart, SurfaceExpr};

use super::types::ElabError;

/// Elaborate a surface expression into a kernel expression.
///
/// This is the main entry point for elaboration. It dispatches to
/// specialized elaboration functions based on the expression form.
///
/// An error that leaves this node is reported with the node's span to
/// [`super::error_span`], which keeps the innermost node of the error that
/// reaches the declaration (see [`crate::elab_decl::elaborate_decl_located`]).
pub fn elaborate_expr(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    let node = super::term_info::open(ctx, expr, None);
    let result = elaborate_expr_node(ctx, expr);
    if let Err(error) = &result {
        super::error_span::record_at(&expr.span, &report_span(expr, error), error);
    }
    super::term_info::close(ctx, node, expr, &result);
    result
}
/// Where Lean reports `error` of the node `expr`: an unknown field at the field name (Lean's
/// `elabAppLValsAux` throws at the field's syntax: `foo` of `xs.foo`), else the node. A field
/// name follows its `.` directly, so it is the end of the node's span.
fn report_span(expr: &Located<SurfaceExpr>, error: &ElabError) -> oxilean_parse::Span {
    match (&expr.value, error) {
        (SurfaceExpr::Proj(_, field), e) if e.text().starts_with("Invalid field") => {
            let len = field.chars().count();
            let start = expr.span.end.saturating_sub(len).max(expr.span.start);
            let column = expr.span.column + (start - expr.span.start);
            oxilean_parse::Span::new(start, expr.span.end, expr.span.line, column)
        }
        _ => expr.span.clone(),
    }
}
/// The dispatch of [`elaborate_expr`] on the form of the node.
fn elaborate_expr_node(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    match &expr.value {
        SurfaceExpr::Sort(sort) => elaborate_sort(sort),
        // Lean's `sorry` without an expected type: of a fresh type the context determines.
        SurfaceExpr::Var(name) if name == "sorry" && super::sorry_term::admits_sorry(ctx) => {
            super::sorry_term::elaborate_sorry(ctx, None, &expr.span)
        }
        SurfaceExpr::Var(name) => elaborate_var(ctx, name),
        SurfaceExpr::App(fun, arg) => elaborate_app(ctx, fun, arg, false),
        SurfaceExpr::Lam(binders, body) => elaborate_lambda(ctx, binders, body, None),
        SurfaceExpr::Pi(binders, body) => elaborate_pi(ctx, binders, body),
        SurfaceExpr::Let(name, ty_opt, val, body) => {
            elaborate_let(ctx, name, ty_opt.as_deref(), val, body, None)
        }
        SurfaceExpr::Lit(lit) => Ok(Expr::Lit(convert_literal(lit.clone()))),
        SurfaceExpr::Ann(inner, ty) => elaborate_annotation(ctx, inner, ty),
        SurfaceExpr::Hole => elaborate_hole(ctx, &expr.span),
        SurfaceExpr::Proj(inner, field) => elaborate_proj(ctx, inner, field),
        SurfaceExpr::If(cond, then_branch, else_branch) => {
            elaborate_if(ctx, cond, then_branch, else_branch)
        }
        SurfaceExpr::Match(scrutinee, arms) => elaborate_match(ctx, scrutinee, arms),
        SurfaceExpr::Do(actions) => elaborate_do(ctx, actions),
        SurfaceExpr::Have(name, ty, proof, body) => elaborate_have(ctx, name, ty, proof, body),
        SurfaceExpr::Suffices(name, ty, body) => {
            let expected = ctx.expected_type().cloned();
            elaborate_suffices(ctx, name, ty, body, expected.as_ref())
        }
        SurfaceExpr::Show(ty, inner) => elaborate_show(ctx, ty, inner),
        SurfaceExpr::NamedArg(fun, arg_name, val) => elaborate_named_arg(ctx, fun, arg_name, val),
        SurfaceExpr::AnonymousCtor(fields) => elaborate_anonymous_ctor(ctx, fields),
        SurfaceExpr::ListLit(elems) => elaborate_list_lit(ctx, elems),
        SurfaceExpr::Tuple(elems) => elaborate_tuple(ctx, &expr.span, elems),
        SurfaceExpr::Return(inner) => elaborate_return(ctx, inner),
        SurfaceExpr::StringInterp(parts) => elaborate_string_interp(ctx, parts),
        SurfaceExpr::Range(lo, hi) => elaborate_range(ctx, lo.as_deref(), hi.as_deref()),
        SurfaceExpr::ByTactic(block) => super::tactic_block::elaborate_by_tactic(ctx, block),
        SurfaceExpr::Calc(steps) => elaborate_calc(ctx, steps),
        SurfaceExpr::CalcFrom(_, _)
        | SurfaceExpr::MultiMatch(_)
        | SurfaceExpr::LamAlts(_)
        | SurfaceExpr::LetPattern(_)
        | SurfaceExpr::NestedAction(_) => super::term_forms::elaborate_block_term(ctx, expr),
        SurfaceExpr::Notation(app) => elaborate_notation(ctx, app),
    }
}
/// Elaborate a notation application: its expansion with the arguments
/// substituted. A notation whose expansion is not a usable term is an
/// explicit error, never a hole.
fn elaborate_notation(
    ctx: &mut ElabContext,
    app: &oxilean_parse::ast_impl::NotationApp,
) -> Result<Expr, ElabError> {
    // A builtin form of Lean (`h ▸ e`, `subst`) is elaborated by a function of Lean's elaborator
    // that OxiLean does not have: the named outcome "not elaborated", not a failure of the proof.
    if let oxilean_parse::notation_system::Expansion::Builtin(parser) = &app.def.expansion {
        let symbol = app
            .def
            .atoms()
            .map(|a| a.text())
            .collect::<Vec<_>>()
            .join(" ");
        return Err(ElabError::not_elaborated(format!(
            "OxiLean does not elaborate the notation `{symbol}` yet: Lean elaborates it with its \
             own elaborator function for `{parser}`, which OxiLean does not have"
        )));
    }
    let expanded = app.expand().map_err(|e| {
        ElabError::could_not_check(format!(
            "notation `{}` cannot be elaborated: {e}",
            app.def.name
        ))
    })?;
    elaborate_expr(ctx, &expanded)
}
/// Elaborate an expression with an expected type.
///
/// When the expected type is known, we can:
/// - Use Pi domain as lambda binder type
/// - Propagate expected types through let bodies
/// - Insert coercions if the types don't match directly
pub fn elaborate_with_expected_type(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
    expected_ty: &Expr,
) -> Result<Expr, ElabError> {
    let node = super::term_info::open(ctx, expr, Some(expected_ty));
    let result = elaborate_with_expected_node(ctx, expr, expected_ty);
    super::term_info::close(ctx, node, expr, &result);
    result
}
/// The dispatch of [`elaborate_with_expected_type`] on the form of the node.
fn elaborate_with_expected_node(
    ctx: &mut ElabContext,
    expr: &Located<SurfaceExpr>,
    expected_ty: &Expr,
) -> Result<Expr, ElabError> {
    match &expr.value {
        SurfaceExpr::Lam(binders, body) => elaborate_lambda(ctx, binders, body, Some(expected_ty)),
        SurfaceExpr::Let(name, ty_opt, val, body) => {
            elaborate_let(ctx, name, ty_opt.as_deref(), val, body, Some(expected_ty))
        }
        // Lean's `sorry` (in an admitting session; otherwise an ordinary name).
        SurfaceExpr::Suffices(name, ty, body) => {
            elaborate_suffices(ctx, name, ty, body, Some(expected_ty))
        }
        SurfaceExpr::Var(name) if name == "sorry" && super::sorry_term::admits_sorry(ctx) => {
            super::sorry_term::elaborate_sorry(ctx, Some(expected_ty), &expr.span)
        }
        SurfaceExpr::Hole => {
            let (id, meta) = ctx.fresh_meta(expected_ty.clone());
            ctx.mark_meta_origin(id, crate::context::MetaOrigin::Hole);
            super::tactic_terms::log_hole(&expr.span, id, expected_ty);
            Ok(meta)
        }
        // `have x : t := e; b` (also Lean's expansion of a term-mode `suffices`): the body `b`
        // proves the expected type.
        SurfaceExpr::Have(..) => {
            ctx.push_expected_type(Some(expected_ty.clone()));
            let result = elaborate_expr(ctx, expr);
            ctx.pop_expected_type();
            result
        }
        // A `by` block proves the expected type: its goal.
        SurfaceExpr::ByTactic(block) => {
            ctx.push_expected_type(Some(expected_ty.clone()));
            let result = super::tactic_block::elaborate_by_tactic(ctx, block);
            ctx.pop_expected_type();
            result
        }
        SurfaceExpr::If(cond, then_b, else_b) => {
            elaborate_if_with_expected(ctx, cond, then_b, else_b, expected_ty)
        }
        SurfaceExpr::AnonymousCtor(fields) => {
            super::anon_ctor::elaborate_anonymous_ctor_with_expected(ctx, fields, expected_ty)
        }
        SurfaceExpr::ListLit(elems) => elaborate_list_lit_with_expected(ctx, elems, expected_ty),
        // `(a, b)` against an expected type: Lean's expansion `Prod.mk a b` against it.
        SurfaceExpr::Tuple(elems) if elems.len() >= 2 => match tuple_expansion(&expr.span, elems) {
            Some(app) => elaborate_with_expected_type(ctx, &app, expected_ty),
            None => elaborate_expr(ctx, expr),
        },
        SurfaceExpr::App(..) => {
            match super::app_expected::elaborate_app_with_expected(ctx, expr, expected_ty) {
                Some(result) => result,
                None => {
                    let elaborated = elaborate_expr(ctx, expr)?;
                    super::app_unify::unify_with_expected(ctx, &elaborated, expected_ty);
                    Ok(elaborated)
                }
            }
        }
        _ => {
            let elaborated = elaborate_expr(ctx, expr)?;
            // A bare constant against an expected type gets its implicit arguments, which the
            // expected type then determines (`rfl : a = a`).
            let elaborated = if is_bare_reference(&elaborated) {
                insert_implicit_args(ctx, elaborated)?
            } else {
                elaborated
            };
            super::app_unify::unify_with_expected(ctx, &elaborated, expected_ty);
            Ok(elaborated)
        }
    }
}
fn elaborate_sort(sort: &SortKind) -> Result<Expr, ElabError> {
    match sort {
        SortKind::Type => Ok(Expr::Sort(Level::succ(Level::zero()))),
        SortKind::Prop => Ok(Expr::Sort(Level::zero())),
        // `Type n` is `Sort (n + 1)`, `Sort n` is `Sort n` for a numeral `n`.
        SortKind::TypeU(u) => numeral_level(u)
            .map(|l| Expr::Sort(Level::succ(l)))
            .ok_or_else(|| universe_parameter_error(u)),
        SortKind::SortU(u) => numeral_level(u)
            .map(Expr::Sort)
            .ok_or_else(|| universe_parameter_error(u)),
    }
}
/// The level of the numeral `n` (`0`, `1`, …), or `None` for anything else.
fn numeral_level(n: &str) -> Option<Level> {
    let k: u32 = n.trim().parse().ok()?;
    Some((0..k).fold(Level::zero(), |l, _| Level::succ(l)))
}
/// A universe level that is not a numeral (`Sort u`, `Type u`, `Type (max u v)`): the legacy
/// elaborator has no universe parameters (it would build a term its kernel rejects), so the
/// declaration is a named outcome before the kernel is asked (S1-02 of round 3).
pub(crate) fn universe_parameter_error(level: &str) -> ElabError {
    ElabError::not_elaborated(format!(
        "OxiLean does not elaborate universe parameters yet (`{}`)",
        level.trim()
    ))
}
fn elaborate_var(ctx: &mut ElabContext, name: &str) -> Result<Expr, ElabError> {
    if let Some(entry) = ctx.lookup_local(&Name::str(name)) {
        return Ok(Expr::FVar(entry.fvar));
    }
    use super::resolve::{resolve_here, Resolution};
    match resolve_here(ctx.env(), name) {
        Resolution::Unique(found) => {
            if let Some(decl) = ctx.env().get(&found) {
                // A declaration OxiLean did not elaborate, added with a failed-term sorry in its
                // type (`def p0 : Pair2 := …` after a `structure Pair2` OxiLean did not
                // elaborate): OxiLean does not know its type, so every use is the use of that
                // declaration.
                if !crate::admit::sorries_in(decl.ty()).is_empty() {
                    if let Some(limit) = crate::verdict::names::gap_use(&found.to_string()) {
                        return Err(ElabError::Limit(limit));
                    }
                }
            }
            Ok(Expr::Const(found, vec![]))
        }
        Resolution::Ambiguous(found) => {
            let shown: Vec<String> = found.iter().map(|c| format!("`{c}`")).collect();
            Err(ElabError::not_elaborated(format!(
                "Lean resolves `{name}` to several constants ({}) and keeps the ones the term \
                 elaborates with; OxiLean does not elaborate overloaded names yet",
                shown.join(", ")
            )))
        }
        Resolution::Absent { target } => Err(crate::verdict::names::absent_target(name, &target)),
        Resolution::Nothing => Err(crate::verdict::names::unknown_name(ctx.env(), name)),
    }
}
/// Elaborate a function application.
///
/// This handles implicit argument insertion: if the function type
/// has implicit parameters, fresh metavariables are created for them.
///
/// When `explicit` is true (for `@` prefixed applications), no implicit
/// insertion is performed.
fn elaborate_app(
    ctx: &mut ElabContext,
    fun: &Located<SurfaceExpr>,
    arg: &Located<SurfaceExpr>,
    explicit: bool,
) -> Result<Expr, ElabError> {
    let fun_expr = elaborate_expr(ctx, fun)?;
    // Lean's `elabAppArgs` takes an argument only while the function's type is a `Π`: when it
    // is an unsolved metavariable applied to arguments (`Eq.subst p h hp`, the motive not yet
    // known), Lean first solves the postponed problems, which fail or decide the type, and the
    // argument is not elaborated before. OxiLean does not postpone: the argument is left
    // unelaborated and the application is OxiLean's limit.
    if fun_type_is_pending(ctx, &fun_expr) {
        return Err(ElabError::could_not_check(
            "the type of the function applied here is not known yet (Lean solves its postponed \
             problems first, which OxiLean does not do)"
                .to_string(),
        ));
    }
    let arg_expr = elaborate_expr(ctx, arg)?;
    // A constant or local in argument position gets its own implicit arguments (`h rfl`).
    let arg_expr = if is_bare_reference(&arg_expr) {
        insert_implicit_args(ctx, arg_expr)?
    } else {
        arg_expr
    };
    if explicit {
        super::app_unify::unify_argument(ctx, &fun_expr, &arg_expr);
        super::mismatch::ensure_argument(ctx, &fun_expr, &arg_expr, &arg.span)?;
        return Ok(Expr::App(Node::new(fun_expr), Node::new(arg_expr)));
    }
    let fun_with_implicits = insert_implicit_args(ctx, fun_expr)?;
    super::app_unify::unify_argument(ctx, &fun_with_implicits, &arg_expr);
    super::mismatch::ensure_argument(ctx, &fun_with_implicits, &arg_expr, &arg.span)?;
    Ok(Expr::App(
        Node::new(fun_with_implicits),
        Node::new(arg_expr),
    ))
}
/// Whether the type of the application `fun` is an unsolved metavariable applied to arguments
/// (`?motive b`): no `Π` OxiLean can read, and none it may assume.
fn fun_type_is_pending(ctx: &ElabContext, fun: &Expr) -> bool {
    if !matches!(fun, Expr::App(..)) {
        return false;
    }
    // The type as the binders give it, before the solutions of this elaboration: Lean's
    // `fTypeIsForall` sees `?motive b` while the constraint that would decide `?motive`
    // (`?motive ?a =?= a = b`, no pattern) is postponed.
    let Some(ty) = super::app_unify::raw_type(ctx, fun) else {
        return false;
    };
    let mut head = &ty;
    let mut applied = false;
    while let Expr::App(f, _) = head {
        head = f;
        applied = true;
    }
    applied && matches!(head, Expr::FVar(fv) if fv.0 >= crate::unify::MVAR_OFFSET)
}
/// Whether `e` is a bare constant or local (not a metavariable): such a term in an explicit
/// position gets its leading implicit arguments inserted, as Lean does.
pub(super) fn is_bare_reference(e: &Expr) -> bool {
    match e {
        Expr::Const(..) => true,
        Expr::FVar(fv) => fv.0 < crate::unify::MVAR_OFFSET,
        _ => false,
    }
}
/// Insert implicit arguments for a function expression.
///
/// Examines the inferred type of the function and, for each leading
/// implicit/instance-implicit parameter, creates a fresh metavariable.
pub(super) fn insert_implicit_args(ctx: &mut ElabContext, fun: Expr) -> Result<Expr, ElabError> {
    let fun_ty = try_infer_type(ctx, &fun);
    match fun_ty {
        Some(ty) => insert_implicits_from_type(ctx, fun, &ty),
        None => Ok(fun),
    }
}
/// Given a function and its type, insert metavariables for leading implicit args.
fn insert_implicits_from_type(
    ctx: &mut ElabContext,
    mut fun: Expr,
    fun_ty: &Expr,
) -> Result<Expr, ElabError> {
    let mut ty = fun_ty.clone();
    loop {
        match &ty {
            Expr::Pi(BinderInfo::Implicit, _name, dom, cod)
            | Expr::Pi(BinderInfo::StrictImplicit, _name, dom, cod) => {
                let (_id, meta) = ctx.fresh_meta((**dom).clone());
                fun = Expr::App(Node::new(fun), Node::new(meta.clone()));
                ty = oxilean_kernel::instantiate(cod, &meta);
            }
            Expr::Pi(BinderInfo::InstImplicit, _name, dom, cod) => {
                let inst = try_synthesize_or_meta(ctx, dom);
                fun = Expr::App(Node::new(fun), Node::new(inst.clone()));
                ty = oxilean_kernel::instantiate(cod, &inst);
            }
            _ => break,
        }
    }
    Ok(fun)
}
/// Try to synthesize a type class instance, or create a metavar.
pub(super) fn try_synthesize_or_meta(ctx: &mut ElabContext, class_ty: &Expr) -> Expr {
    if let Some(class_name) = extract_head_const(class_ty) {
        if let Some(decl) = ctx.env().get(&class_name) {
            return Expr::Const(decl.name().clone(), vec![]);
        }
    }
    let (_id, meta) = ctx.fresh_meta(class_ty.clone());
    meta
}
/// Extract the head constant from an expression (unwrapping applications).
fn extract_head_const(expr: &Expr) -> Option<Name> {
    match expr {
        Expr::Const(name, _) => Some(name.clone()),
        Expr::App(f, _) => extract_head_const(f),
        _ => None,
    }
}
/// Try to infer the type of an expression (simplified).
///
/// This is a best-effort type inference used during implicit insertion.
/// It returns None if the type cannot be easily determined.
fn try_infer_type(ctx: &ElabContext, expr: &Expr) -> Option<Expr> {
    match expr {
        Expr::FVar(fvar) => ctx.lookup_fvar(*fvar).map(|e| e.ty.clone()),
        Expr::Const(name, levels) => ctx.env().instantiate_const_type(name, levels),
        _ => None,
    }
}
/// Elaborate a named argument application: `f (x := val)`.
///
/// Named arguments allow specifying which parameter receives the value,
/// reordering arguments and skipping implicit ones.
///
/// Algorithm:
/// 1. Elaborate `f` to get `fun_expr` and try to infer its Pi-type.
/// 2. Walk the Pi-type's leading binders (inserting fresh metavars for
///    implicit/instance ones) until we find a binder whose name matches
///    `arg_name`.
/// 3. Apply the elaborated value at the matching position.
/// 4. If the name is not found, fall back to positional application.
fn elaborate_named_arg(
    ctx: &mut ElabContext,
    fun: &Located<SurfaceExpr>,
    arg_name: &str,
    val: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    let fun_expr = elaborate_expr(ctx, fun)?;
    let val_expr = elaborate_expr(ctx, val)?;
    let fun_ty = try_infer_type(ctx, &fun_expr);
    if let Some(ty) = fun_ty {
        let mut cur_fun = fun_expr;
        let mut cur_ty = ty;
        loop {
            match cur_ty {
                Expr::Pi(binder_info, ref param_name, ref dom, ref cod) => {
                    let pname_str = format!("{}", param_name);
                    if pname_str == arg_name {
                        return Ok(Expr::App(Node::new(cur_fun), Node::new(val_expr)));
                    }
                    match binder_info {
                        BinderInfo::Default => {
                            let (_id, meta) = ctx.fresh_meta((**dom).clone());
                            cur_fun = Expr::App(Node::new(cur_fun), Node::new(meta.clone()));
                            cur_ty = oxilean_kernel::instantiate(cod, &meta);
                        }
                        _ => {
                            let (_id, meta) = ctx.fresh_meta((**dom).clone());
                            cur_fun = Expr::App(Node::new(cur_fun), Node::new(meta.clone()));
                            cur_ty = oxilean_kernel::instantiate(cod, &meta);
                        }
                    }
                }
                _ => {
                    return Ok(Expr::App(Node::new(cur_fun), Node::new(val_expr)));
                }
            }
        }
    } else {
        let fun_with_implicits = insert_implicit_args(ctx, fun_expr)?;
        Ok(Expr::App(
            Node::new(fun_with_implicits),
            Node::new(val_expr),
        ))
    }
}
fn elaborate_lambda(
    ctx: &mut ElabContext,
    binders: &[oxilean_parse::Binder],
    body: &Located<SurfaceExpr>,
    expected_ty: Option<&Expr>,
) -> Result<Expr, ElabError> {
    if binders.is_empty() {
        return match expected_ty {
            Some(ety) => elaborate_with_expected_type(ctx, body, ety),
            None => elaborate_expr(ctx, body),
        };
    }
    // Lean's `fun` elaborates against the expected type in weak head normal form
    // (`Lean.Elab.Term.elabFunBinders` / `whnf` of the expected type): `¬p` is `p → False`,
    // `a ≠ b` is `a = b → False` (S1-10 of round 3).
    let reduced;
    let expected_ty = match expected_ty {
        Some(ety) if !matches!(ety, Expr::Pi(..)) && !super::binders::has_unsolved_meta(ety) => {
            reduced = super::app_unify::whnf_unleveled(ctx, ety);
            if matches!(reduced, Expr::Pi(..)) {
                Some(&reduced)
            } else {
                Some(ety)
            }
        }
        other => other,
    };
    let binder = &binders[0];
    let ty = if let Some(ty_surf) = &binder.ty {
        super::term_info::binder_type(
            ctx,
            ty_surf,
            &binder.name,
            crate::info_tree::BinderOrigin::Fun,
            super::term_info::binder_kind(&binder.info),
        )
        .inspect(|t| ctx.mark_binder_type(t, &binder.name))?
    } else if let Some(Expr::Pi(_, _, dom, _)) = expected_ty {
        (**dom).clone()
    } else {
        let (meta_id, meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
        ctx.mark_meta_origin(
            meta_id,
            crate::context::MetaOrigin::BinderType(binder.name.clone()),
        );
        meta
    };
    // Lean names a `_` binder with a fresh inaccessible name (`x✝`, `mkFreshBinderName`).
    let local_name = if binder.name == "_" {
        "x\u{271d}"
    } else {
        binder.name.as_str()
    };
    let fvar = ctx.push_local(Name::str(local_name), ty.clone(), None);
    let scope = super::term_info::enter_binder(
        ctx,
        &binder.name,
        fvar,
        crate::info_tree::BinderOrigin::Fun,
        super::term_info::binder_kind(&binder.info),
    );
    let inner_expected = match expected_ty {
        Some(Expr::Pi(_, _, _, cod)) => Some(super::binders::open_binder(cod, fvar)),
        _ => None,
    };
    let body_expr = if binders.len() > 1 {
        elaborate_lambda(ctx, &binders[1..], body, inner_expected.as_ref())
    } else {
        match &inner_expected {
            // Lean's `fun` elaborates its body ensuring the codomain: "Type mismatch" at it.
            Some(ety) => elaborate_with_expected_type(ctx, body, ety).and_then(|e| {
                super::mismatch::ensure_rfl(ctx, &e, ety, &body.span)?;
                super::mismatch::ensure_type(ctx, &e, ety, &body.span)?;
                Ok(e)
            }),
            None => elaborate_expr(ctx, body),
        }
    };
    super::term_info::leave_binder(ctx, scope);
    let body_expr = match body_expr {
        Ok(e) => super::binders::close_binder(ctx, fvar, &e),
        Err(e) => {
            ctx.pop_local();
            return Err(e);
        }
    };
    ctx.pop_local();
    Ok(Expr::Lam(
        convert_binder_kind(&binder.info),
        Name::str(local_name),
        Node::new(super::binders::instantiate_solved_metas(ctx, &ty)),
        Node::new(body_expr),
    ))
}
fn elaborate_pi(
    ctx: &mut ElabContext,
    binders: &[oxilean_parse::Binder],
    body: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    if binders.is_empty() {
        return elaborate_expr(ctx, body);
    }
    let binder = &binders[0];
    // A binder without a type (`∀ n, P n`) gets a metavariable for its type, which the body
    // determines (`P n` with `P : Nat → Prop` solves it to `Nat`), as Lean elaborates it.
    let ty = if let Some(ty_surf) = &binder.ty {
        super::term_info::binder_type(
            ctx,
            ty_surf,
            &binder.name,
            crate::info_tree::BinderOrigin::Forall,
            super::term_info::binder_kind(&binder.info),
        )
        .inspect(|t| ctx.mark_binder_type(t, &binder.name))?
    } else {
        let (meta_id, meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
        ctx.mark_meta_origin(
            meta_id,
            crate::context::MetaOrigin::BinderType(binder.name.clone()),
        );
        meta
    };
    let fvar = ctx.push_local(Name::str(&binder.name), ty.clone(), None);
    let scope = super::term_info::enter_binder(
        ctx,
        &binder.name,
        fvar,
        crate::info_tree::BinderOrigin::Forall,
        super::term_info::binder_kind(&binder.info),
    );
    let body_expr = if binders.len() > 1 {
        elaborate_pi(ctx, &binders[1..], body)
    } else {
        elaborate_expr(ctx, body)
    };
    super::term_info::leave_binder(ctx, scope);
    let body_expr = match body_expr {
        Ok(e) => super::binders::close_binder(ctx, fvar, &e),
        Err(e) => {
            ctx.pop_local();
            return Err(e);
        }
    };
    ctx.pop_local();
    let ty = super::binders::instantiate_solved_metas(ctx, &ty);
    if binder.ty.is_none() && super::binders::has_unsolved_meta(&ty) {
        return Err(ElabError::could_not_check(format!(
            "failed to infer binder type of `{}`",
            binder.name
        )));
    }
    Ok(Expr::Pi(
        convert_binder_kind(&binder.info),
        Name::str(&binder.name),
        Node::new(ty),
        Node::new(body_expr),
    ))
}
/// The type of the elaborated value `e` in the context: read off its head when it is an
/// application of a constant or local, else inferred by the kernel when `e` holds no open
/// metavariable.
fn value_type(ctx: &ElabContext, e: &Expr) -> Option<Expr> {
    if let Some(ty) = super::app_unify::spine_type(ctx, e) {
        return Some(ty);
    }
    let e = super::binders::instantiate_solved_metas(ctx, e);
    if super::binders::has_unsolved_meta(&e) {
        return None;
    }
    let mut tc = oxilean_kernel::TypeChecker::new(ctx.env());
    for entry in ctx.locals() {
        tc.push_local(oxilean_kernel::LocalDecl {
            fvar: entry.fvar,
            name: entry.name.clone(),
            ty: entry.ty.clone(),
            val: entry.val.clone(),
        });
    }
    let e = super::levels::infer_universe_levels(ctx.env(), &e);
    // The elaborator's constants carry no universe levels (they are read off the finished term).
    tc.infer_type(&e)
        .ok()
        .map(|t| super::app_unify::erase_levels(&t))
}
fn elaborate_let(
    ctx: &mut ElabContext,
    name: &str,
    ty_opt: Option<&Located<SurfaceExpr>>,
    val: &Located<SurfaceExpr>,
    body: &Located<SurfaceExpr>,
    expected_ty: Option<&Expr>,
) -> Result<Expr, ElabError> {
    let val_expr = elaborate_expr(ctx, val)?;
    let ty_expr = if let Some(ty_surf) = ty_opt {
        super::term_info::binder_type(
            ctx,
            ty_surf,
            name,
            crate::info_tree::BinderOrigin::Let,
            crate::info_tree::BinderKind::Explicit,
        )?
    } else if let Some(ty) = value_type(ctx, &val_expr) {
        // Lean's `let x := v`: the type of `x` is the type of `v` (`elabLetDeclAux`: the value
        // is elaborated first, its type inferred).
        ty
    } else {
        let (id, meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
        ctx.mark_meta_origin(id, crate::context::MetaOrigin::LetType(name.to_string()));
        meta
    };
    let fvar = ctx.push_local(Name::str(name), ty_expr.clone(), Some(val_expr.clone()));
    let scope = super::term_info::enter_binder(
        ctx,
        name,
        fvar,
        crate::info_tree::BinderOrigin::Let,
        crate::info_tree::BinderKind::Explicit,
    );
    let body_expr = match expected_ty {
        Some(ety) => elaborate_with_expected_type(ctx, body, ety),
        None => elaborate_expr(ctx, body),
    };
    super::term_info::leave_binder(ctx, scope);
    let body_expr = match body_expr {
        Ok(e) => super::binders::close_binder(ctx, fvar, &e),
        Err(e) => {
            ctx.pop_local();
            return Err(e);
        }
    };
    ctx.pop_local();
    Ok(Expr::Let(
        Name::str(name),
        Node::new(ty_expr),
        Node::new(val_expr),
        Node::new(body_expr),
    ))
}
fn elaborate_annotation(
    ctx: &mut ElabContext,
    inner: &Located<SurfaceExpr>,
    ty: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    let ty_expr = elaborate_expr(ctx, ty)?;
    elaborate_with_expected_type(ctx, inner, &ty_expr)
}
fn elaborate_hole(ctx: &mut ElabContext, span: &oxilean_parse::Span) -> Result<Expr, ElabError> {
    let ty = ctx
        .expected_type()
        .cloned()
        .unwrap_or_else(|| Expr::Sort(Level::zero()));
    let (id, meta) = ctx.fresh_meta(ty.clone());
    ctx.mark_meta_origin(id, crate::context::MetaOrigin::Hole);
    super::tactic_terms::log_hole(span, id, &ty);
    Ok(meta)
}
fn elaborate_proj(
    ctx: &mut ElabContext,
    inner: &Located<SurfaceExpr>,
    field: &str,
) -> Result<Expr, ElabError> {
    // `Nat.zero` reaches the elaborator as the projection `zero` of `Nat`. As in Lean, a dotted
    // identifier names a constant when one has that name (and its first component is not a
    // local, whose fields a projection reads).
    if let Some(constant) = dotted_constant(ctx, inner, field) {
        return Ok(constant);
    }
    let expr_elab = match elaborate_expr(ctx, inner) {
        Ok(e) => e,
        // Lean resolves the dotted identifier `Bar.Typ` as a whole: when no prefix of it is a
        // local or a constant, the error is "Unknown identifier `Bar.Typ`" at the whole
        // identifier (never auto-bound: only an atomic name is), not an error at `Bar`. A prefix
        // that names something OxiLean does not elaborate (a notation head, a constant of
        // Lean's library, a declaration of the file it did not elaborate) keeps that sentence.
        Err(e) => {
            return Err(match dotted_identifier(&inner.value, field) {
                Some((full, _)) if !e.is_unsupported() && unknown_prefix(&inner.value, &e) => {
                    crate::verdict::names::unknown_name(ctx.env(), &full)
                }
                _ => e,
            })
        }
    };
    if let Some(resolved) = super::field_access::resolve_field(ctx, &expr_elab, field) {
        return Ok(resolved);
    }
    match infer_projection_index(ctx, &expr_elab, field) {
        Some(idx) => Ok(Expr::Proj(Name::str(field), idx, Node::new(expr_elab))),
        None => Err(unknown_field_error(ctx, inner, &expr_elab, field)),
    }
}
/// Lean's error for a field that names nothing (GK-B03: it was projection number 1): a dotted
/// identifier whose prefix is a constant is an unknown constant (`Nat.bar_baz`); otherwise the
/// type has no such field (`Invalid field `foo`: The environment does not contain `List.foo`, …`).
fn unknown_field_error(
    ctx: &ElabContext,
    inner: &Located<SurfaceExpr>,
    expr: &Expr,
    field: &str,
) -> ElabError {
    if let (Expr::Const(..), Some((full, _))) = (expr, dotted_identifier(&inner.value, field)) {
        return crate::verdict::names::unknown_constant(ctx.env(), &full);
    }
    let names: std::collections::HashMap<oxilean_kernel::FVarId, String> = ctx
        .locals()
        .iter()
        .map(|l| (l.fvar, l.name.to_string()))
        .collect();
    let show = |e: &Expr| crate::tactic::trace::render::print_expr(ctx.env(), e, &names);
    let ty = try_infer_type(ctx, expr);
    let head = ty
        .as_ref()
        .and_then(extract_head_const)
        .map(|n| n.to_string())
        .unwrap_or_default();
    let ty_text = ty.as_ref().map(show).unwrap_or_default();
    // The field verdict: a library constant, a file gap, or Lean's "Invalid field" when the
    // type is one whose fields OxiLean knows completely.
    crate::verdict::fields::unknown_field(&head, field, || {
        format!(
            "Invalid field `{field}`: The environment does not contain `{head}.{field}`, so it is not possible to project the field `{field}` from an expression\n  {}\nof type `{ty_text}`",
            show(expr)
        )
    })
}
/// Whether `error` is the elaborator's error for the unknown identifier `inner` (an identifier
/// or a dotted chain of them that names nothing): the certified "Unknown identifier" of the names verdict
/// ([`crate::verdict::names::unknown_name`]) for its spelling.
fn unknown_prefix(inner: &SurfaceExpr, error: &ElabError) -> bool {
    let spelled = match inner {
        SurfaceExpr::Var(n) => n.clone(),
        SurfaceExpr::Proj(i, f) => match dotted_identifier(&i.value, f) {
            Some((full, _)) => full,
            None => return false,
        },
        _ => return false,
    };
    error.text().ends_with(&format!("`{spelled}`"))
        && matches!(
            error.cert_kind(),
            Some(crate::verdict::CertKind::UnknownName)
        )
}
/// The dotted identifier `inner.field`, when `inner` is an identifier or a chain of them.
fn dotted_identifier(inner: &SurfaceExpr, field: &str) -> Option<(String, String)> {
    fn spell(e: &SurfaceExpr) -> Option<String> {
        match e {
            SurfaceExpr::Var(n) => Some(n.clone()),
            SurfaceExpr::Proj(i, f) => Some(format!("{}.{}", spell(&i.value)?, f)),
            _ => None,
        }
    }
    let prefix = spell(inner)?;
    let head = prefix.split('.').next().unwrap_or_default().to_string();
    Some((format!("{}.{}", prefix, field), head))
}
/// The constant named by the dotted identifier `inner.field`, if the environment has one and the
/// identifier does not start with a local. The environment spells names both as one string
/// component (`Name::str("Nat.zero")`, as the builtins and the elaborator do) and as a chain of
/// components (`Name::from_str`); both are tried.
fn dotted_constant(ctx: &ElabContext, inner: &Located<SurfaceExpr>, field: &str) -> Option<Expr> {
    let (full, head) = dotted_identifier(&inner.value, field)?;
    if ctx.lookup_local(&Name::str(&head)).is_some() {
        return None;
    }
    [Name::str(&full), Name::from_str(&full)]
        .into_iter()
        .find(|n| ctx.env().get(n).is_some() || ctx.env().find(n).is_some())
        .map(|n| Expr::Const(n, vec![]))
}
/// Try to determine the field index from the expression's type.
///
/// Looks up the inductive (structure) type of `expr` and searches for the
/// constructor field named `field`.  Returns the 0-based field index if
/// found, `None` when the type has no such field.
///
/// Numeric field names (e.g. `.1`, `.2`) are handled as direct indices.
fn infer_projection_index(ctx: &ElabContext, expr: &Expr, field: &str) -> Option<u32> {
    if let Ok(n) = field.parse::<u32>() {
        return Some(n.saturating_sub(1));
    }
    let ty = try_infer_type(ctx, expr)?;
    let struct_name = extract_head_const(&ty)?;
    let iv = ctx.env().get_inductive_val(&struct_name)?;
    let ctor_name = iv.ctors.first()?;
    let ctor_decl = ctx.env().get(ctor_name)?;
    let mut idx: u32 = 0;
    let mut cur = ctor_decl.ty();
    while let Expr::Pi(info, param_name, _, cod) = cur {
        if matches!(info, BinderInfo::Default) {
            let pname = format!("{}", param_name);
            if pname == field {
                return Some(idx);
            }
            idx += 1;
        }
        cur = cod.as_ref();
    }
    None
}
/// Elaborate `if cond then t else e`.
///
/// Desugars to `@ite _ cond inst t e` where `inst` is a `Decidable cond` instance.
fn elaborate_if(
    ctx: &mut ElabContext,
    cond: &Located<SurfaceExpr>,
    then_branch: &Located<SurfaceExpr>,
    else_branch: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    let cond_expr = elaborate_expr(ctx, cond)?;
    let then_expr = elaborate_expr(ctx, then_branch)?;
    let else_expr = elaborate_expr(ctx, else_branch)?;
    let ite_const = Expr::Const(Name::str("ite"), vec![]);
    let (meta_id, alpha_meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
    ctx.mark_meta_origin(meta_id, crate::context::MetaOrigin::IteInstance);
    let decidable_ty = Expr::App(
        Node::new(Expr::Const(Name::str("Decidable"), vec![])),
        Node::new(cond_expr.clone()),
    );
    let (meta_id, inst_meta) = ctx.fresh_meta(decidable_ty);
    ctx.mark_meta_origin(meta_id, crate::context::MetaOrigin::IteInstance);
    let result = mk_app5(
        ite_const, alpha_meta, cond_expr, inst_meta, then_expr, else_expr,
    );
    Ok(result)
}
/// Elaborate if-then-else with an expected type.
fn elaborate_if_with_expected(
    ctx: &mut ElabContext,
    cond: &Located<SurfaceExpr>,
    then_branch: &Located<SurfaceExpr>,
    else_branch: &Located<SurfaceExpr>,
    expected_ty: &Expr,
) -> Result<Expr, ElabError> {
    let cond_expr = elaborate_expr(ctx, cond)?;
    let then_expr = elaborate_with_expected_type(ctx, then_branch, expected_ty)?;
    let else_expr = elaborate_with_expected_type(ctx, else_branch, expected_ty)?;
    let ite_const = Expr::Const(Name::str("ite"), vec![]);
    let alpha = expected_ty.clone();
    let decidable_ty = Expr::App(
        Node::new(Expr::Const(Name::str("Decidable"), vec![])),
        Node::new(cond_expr.clone()),
    );
    let (meta_id, inst_meta) = ctx.fresh_meta(decidable_ty);
    ctx.mark_meta_origin(meta_id, crate::context::MetaOrigin::IteInstance);
    let result = mk_app5(ite_const, alpha, cond_expr, inst_meta, then_expr, else_expr);
    Ok(result)
}
/// Elaborate `have h : T := proof; body`.
///
/// Desugars to `(fun (h : T) => body) proof`.
fn elaborate_have(
    ctx: &mut ElabContext,
    name: &str,
    ty: &Located<SurfaceExpr>,
    proof: &Located<SurfaceExpr>,
    body: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    let ty_expr = super::term_info::binder_type(
        ctx,
        ty,
        name,
        crate::info_tree::BinderOrigin::Have,
        crate::info_tree::BinderKind::Explicit,
    )?;
    // The expected type of the whole term, before the proof is elaborated under its own.
    let expected = ctx.expected_type().cloned();
    // The proof is elaborated against the stated type (Lean's `have x : t := e` elaborates `e`
    // with expected type `t`): a `by` proof has `t` as its goal.
    let proof_expr = elaborate_with_expected_type(ctx, proof, &ty_expr)?;
    let fvar = ctx.push_local(Name::str(name), ty_expr.clone(), None);
    let scope = super::term_info::enter_binder(
        ctx,
        name,
        fvar,
        crate::info_tree::BinderOrigin::Have,
        crate::info_tree::BinderKind::Explicit,
    );
    let body_result = match &expected {
        Some(t) => elaborate_with_expected_type(ctx, body, t),
        None => elaborate_expr(ctx, body),
    };
    super::term_info::leave_binder(ctx, scope);
    let body_expr = match body_result {
        Ok(e) => super::binders::close_binder(ctx, fvar, &e),
        Err(e) => {
            ctx.pop_local();
            return Err(e);
        }
    };
    ctx.pop_local();
    let lambda = Expr::Lam(
        BinderInfo::Default,
        Name::str(name),
        Node::new(ty_expr),
        Node::new(body_expr),
    );
    Ok(Expr::App(Node::new(lambda), Node::new(proof_expr)))
}
/// Elaborate `suffices h : T by tactic; body`.
///
/// Desugars similarly to have, but the proof obligation comes from the body.
/// `suffices h : T from body` becomes `(fun (h : T) => current_goal) body`
fn elaborate_suffices(
    ctx: &mut ElabContext,
    name: &str,
    ty: &Located<SurfaceExpr>,
    body: &Located<SurfaceExpr>,
    expected: Option<&Expr>,
) -> Result<Expr, ElabError> {
    // Lean's `suffices h : t by tac; b` (or `from e`): `tac` / `e` proves the goal with `h : t`
    // in scope, and `b` proves `t` (`have h : t := b; e`). The written `by` / `from` part is
    // `body`; the proof of `t` after it is a hole here (GK-B04: `h` was not in scope).
    let ty_expr = super::term_info::binder_type(
        ctx,
        ty,
        name,
        crate::info_tree::BinderOrigin::Suffices,
        crate::info_tree::BinderKind::Explicit,
    )?;
    let fvar = ctx.push_local(Name::str(name), ty_expr.clone(), None);
    let scope = super::term_info::enter_binder(
        ctx,
        name,
        fvar,
        crate::info_tree::BinderOrigin::Suffices,
        crate::info_tree::BinderKind::Explicit,
    );
    let body_result = match expected {
        Some(t) => elaborate_with_expected_type(ctx, body, t),
        None => elaborate_expr(ctx, body),
    };
    super::term_info::leave_binder(ctx, scope);
    let body_expr = match body_result {
        Ok(e) => super::binders::close_binder(ctx, fvar, &e),
        Err(e) => {
            ctx.pop_local();
            return Err(e);
        }
    };
    ctx.pop_local();
    let (meta_id, proof_of_ty) = ctx.fresh_meta(ty_expr.clone());
    ctx.mark_meta_origin(meta_id, crate::context::MetaOrigin::HaveSuffices);
    let lambda = Expr::Lam(
        BinderInfo::Default,
        Name::str(name),
        Node::new(ty_expr),
        Node::new(body_expr),
    );
    Ok(Expr::App(Node::new(lambda), Node::new(proof_of_ty)))
}
/// Elaborate `show T from e`.
///
/// This is essentially a type annotation: elaborates `e` with expected type `T`.
fn elaborate_show(
    ctx: &mut ElabContext,
    ty: &Located<SurfaceExpr>,
    inner: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    let ty_expr = elaborate_expr(ctx, ty)?;
    elaborate_with_expected_type(ctx, inner, &ty_expr)
}
/// Elaborate a match expression.
///
/// This creates a recursor/casesOn application for the scrutinee's type.
fn elaborate_match(
    ctx: &mut ElabContext,
    scrutinee: &Located<SurfaceExpr>,
    arms: &[oxilean_parse::MatchArm],
) -> Result<Expr, ElabError> {
    let scrutinee_expr = elaborate_expr(ctx, scrutinee)?;
    let patterns: Vec<&Located<oxilean_parse::Pattern>> = arms.iter().map(|a| &a.pattern).collect();
    super::term_info::record_pattern_binders(ctx, &patterns);
    // An alternative that binds pattern variables needs Lean's match compilation (the
    // variables are the fields of the matched constructor), which OxiLean does not have yet;
    // elaborating its right-hand side without them would report its variables as unknown.
    let mut bound = Vec::new();
    for arm in arms {
        pattern_variables(ctx, &arm.pattern.value, &mut bound);
    }
    if let Some(first) = bound.first() {
        return Err(ElabError::not_elaborated(format!(
            "OxiLean does not elaborate a `match` whose alternatives bind pattern variables (`{first}`) \
             yet: it needs Lean's match compilation, which is not ported"
        )));
    }
    let scrutinee_ty = try_infer_type(ctx, &scrutinee_expr);
    let mut arm_exprs = Vec::with_capacity(arms.len());
    for arm in arms {
        // A wildcard `_` of the pattern binds an inaccessible local (`x✝`) that Lean's context
        // holds while the right-hand side is elaborated (recorded with real Lean, round 3).
        let wildcards = pattern_wildcards(&arm.pattern.value, true);
        for top_level in &wildcards {
            let ty = match (top_level, &scrutinee_ty) {
                (true, Some(ty)) => ty.clone(),
                _ => {
                    let (meta_id, meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
                    ctx.mark_meta_origin(meta_id, crate::context::MetaOrigin::PatternType);
                    meta
                }
            };
            ctx.push_local(Name::str("x\u{271d}"), ty, None);
        }
        let rhs_result = elaborate_expr(ctx, &arm.rhs);
        for _ in &wildcards {
            ctx.pop_local();
        }
        let rhs_expr = rhs_result?;
        let arm_expr = if let Some(guard) = &arm.guard {
            let guard_expr = elaborate_expr(ctx, guard)?;
            let ite_const = Expr::Const(Name::str("ite"), vec![]);
            let (meta_id, alpha_meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
            ctx.mark_meta_origin(meta_id, crate::context::MetaOrigin::IteInstance);
            let decidable_ty = Expr::App(
                Node::new(Expr::Const(Name::str("Decidable"), vec![])),
                Node::new(guard_expr.clone()),
            );
            let (meta_id, inst_meta) = ctx.fresh_meta(decidable_ty);
            ctx.mark_meta_origin(meta_id, crate::context::MetaOrigin::IteInstance);
            // The fall-through to the next arms needs match compilation: a placeholder that
            // says so, labelled with the guard.
            let sorry_else = crate::admit::placeholder(
                &alpha_meta,
                None,
                crate::admit::session::bytes_of_span(&guard.span),
                crate::admit::Placeholder::MatchGuardFallthrough,
            );
            mk_app5(
                ite_const, alpha_meta, guard_expr, inst_meta, rhs_expr, sorry_else,
            )
        } else {
            rhs_expr
        };
        arm_exprs.push(arm_expr);
    }
    if arms.is_empty() {
        return Err(ElabError::could_not_check("match with no arms".to_string()));
    }
    let cases_on_name = infer_cases_on_name_from_arms(arms).unwrap_or_else(|| Name::str("casesOn"));
    let (motive_id, motive_meta) = ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
    ctx.mark_match_motive(motive_id);
    let mut result = Expr::App(
        Node::new(Expr::Const(cases_on_name, vec![])),
        Node::new(motive_meta),
    );
    result = Expr::App(Node::new(result), Node::new(scrutinee_expr));
    for arm_expr in arm_exprs {
        result = Expr::App(Node::new(result), Node::new(arm_expr));
    }
    Ok(result)
}
/// The wildcards `_` of a `match` pattern, left to right: `true` for the pattern itself, `false`
/// for one inside a constructor or a tuple.
fn pattern_wildcards(pat: &oxilean_parse::Pattern, top: bool) -> Vec<bool> {
    use oxilean_parse::Pattern;
    match pat {
        Pattern::Wild => vec![top],
        Pattern::Var(n) if n == "_" => vec![top],
        Pattern::Var(_) | Pattern::Lit(_) => Vec::new(),
        Pattern::Ctor(_, args) | Pattern::Tuple(args) | Pattern::AnonCtor(args) => args
            .iter()
            .flat_map(|a| pattern_wildcards(&a.value, false))
            .collect(),
        // The alternatives of an or-pattern bind the same variables; Lean's context holds them
        // once.
        Pattern::Or(a, _) => pattern_wildcards(&a.value, top),
        Pattern::Typed(inner, _) => pattern_wildcards(&inner.value, top),
    }
}
/// The variables a `match` pattern binds: its identifiers that name no constant (an identifier
/// naming a constructor, `none`, `true`, is that constructor, as in Lean).
fn pattern_variables(ctx: &ElabContext, pat: &oxilean_parse::Pattern, out: &mut Vec<String>) {
    use oxilean_parse::Pattern;
    match pat {
        Pattern::Wild | Pattern::Lit(_) => {}
        Pattern::Var(n) => {
            // Lean reads a pattern identifier that resolves to a constructor as that
            // constructor, any other identifier as a variable (`processId` of
            // `Lean/Elab/PatternVar.lean`); a name OxiLean cannot settle is no variable.
            use super::resolve::{resolve_here, Resolution};
            let constant = match resolve_here(ctx.env(), n) {
                Resolution::Unique(c) => ctx.env().is_constructor(&c),
                Resolution::Nothing => false,
                Resolution::Ambiguous(_) | Resolution::Absent { .. } => true,
            };
            if !constant {
                out.push(n.clone());
            }
        }
        Pattern::Ctor(_, args) | Pattern::Tuple(args) | Pattern::AnonCtor(args) => {
            for a in args {
                pattern_variables(ctx, &a.value, out);
            }
        }
        Pattern::Or(a, b) => {
            pattern_variables(ctx, &a.value, out);
            pattern_variables(ctx, &b.value, out);
        }
        Pattern::Typed(inner, _) => pattern_variables(ctx, &inner.value, out),
    }
}
/// Attempt to infer the `T.casesOn` constant name from the first constructor
/// pattern encountered in the match arms.
fn infer_cases_on_name_from_arms(arms: &[oxilean_parse::MatchArm]) -> Option<Name> {
    for arm in arms {
        if let Some(ctor) = ctor_name_from_pattern(&arm.pattern.value) {
            if let Some(type_name) = inductive_type_from_ctor(ctor) {
                return Some(Name::from_str(&format!("{}.casesOn", type_name)));
            }
        }
    }
    None
}
/// Extract the top-level constructor name from a pattern, if any.
fn ctor_name_from_pattern(pat: &oxilean_parse::Pattern) -> Option<&str> {
    match pat {
        oxilean_parse::Pattern::Ctor(name, _) => Some(name.as_str()),
        _ => None,
    }
}
/// Map a constructor name to the name of the inductive type that owns it.
/// Returns `None` for constructors of user-defined types (unknown statically).
fn inductive_type_from_ctor(ctor: &str) -> Option<&'static str> {
    let base = if let Some(pos) = ctor.rfind('.') {
        &ctor[pos + 1..]
    } else {
        ctor
    };
    match base {
        "true" | "false" => Some("Bool"),
        "zero" | "succ" => Some("Nat"),
        "nil" | "cons" => Some("List"),
        "some" | "none" => Some("Option"),
        "inl" | "inr" => Some("Sum"),
        "mk" => Some("Prod"),
        "unit" => Some("Unit"),
        "ok" | "error" => Some("Except"),
        _ => None,
    }
}
/// Elaborate do notation by desugaring into bind/pure/let chains.
///
/// - `do { let x := e; body }` → `let x := e in body`
/// - `do { x <- e; body }` → `bind e (fun x => body)`
/// - `do { return e }` → `pure e`
/// - `do { e }` → `e`
fn elaborate_do(
    ctx: &mut ElabContext,
    actions: &[oxilean_parse::DoAction],
) -> Result<Expr, ElabError> {
    if actions.is_empty() {
        return Err(ElabError::could_not_check("empty do block".to_string()));
    }
    // An element of Lean's `do` grammar the parser read only as far as its extent: the block is
    // not elaborated, no part of it (its meaning needs Lean's `do` elaborator: mutable
    // variables, early `return`, loops).
    if let Some(what) = actions.iter().find_map(|a| match a {
        oxilean_parse::DoAction::Unread(what) => Some(what),
        _ => None,
    }) {
        return Err(ElabError::not_elaborated(format!(
            "OxiLean does not elaborate the `do` element `{}` yet: it needs Lean's `do` \
             elaborator, which is not ported",
            what.value
        )));
    }
    let actions = super::term_forms::desugar_do_items(actions)?;
    elaborate_do_actions(ctx, &actions, 0)
}
/// The rest of a `do` block after a binding of `fvar` (already pushed): elaborated, closed over
/// the binder, and the local popped (also on error).
fn elaborate_do_rest(
    ctx: &mut ElabContext,
    actions: &[oxilean_parse::DoAction],
    idx: usize,
    fvar: oxilean_kernel::FVarId,
) -> Result<Expr, ElabError> {
    let rest = elaborate_do_actions(ctx, actions, idx);
    let rest = rest.map(|e| super::binders::close_binder(ctx, fvar, &e));
    ctx.pop_local();
    rest
}
fn elaborate_do_actions(
    ctx: &mut ElabContext,
    actions: &[oxilean_parse::DoAction],
    idx: usize,
) -> Result<Expr, ElabError> {
    if idx >= actions.len() {
        return Err(ElabError::could_not_check(
            "unexpected end of do block".to_string(),
        ));
    }
    let is_last = idx == actions.len() - 1;
    match &actions[idx] {
        oxilean_parse::DoAction::Let(name, val) => {
            let val_expr = elaborate_expr(ctx, val)?;
            if is_last {
                Ok(val_expr)
            } else {
                // Lean's `let x := v` in `do`: the type of `x` is the type of `v`.
                let ty_meta = match value_type(ctx, &val_expr) {
                    Some(ty) => ty,
                    None => {
                        let (meta_id, meta) =
                            ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
                        ctx.mark_meta_origin(
                            meta_id,
                            crate::context::MetaOrigin::DoBindingType(name.clone()),
                        );
                        meta
                    }
                };
                let fvar = ctx.push_local(Name::str(name), ty_meta.clone(), Some(val_expr.clone()));
                let rest = elaborate_do_rest(ctx, actions, idx + 1, fvar)?;
                Ok(Expr::Let(
                    Name::str(name),
                    Node::new(ty_meta),
                    Node::new(val_expr),
                    Node::new(rest),
                ))
            }
        }
        oxilean_parse::DoAction::LetTyped(name, ty, val) => {
            let ty_expr = elaborate_expr(ctx, ty)?;
            let val_expr = elaborate_expr(ctx, val)?;
            if is_last {
                Ok(val_expr)
            } else {
                let fvar = ctx.push_local(Name::str(name), ty_expr.clone(), Some(val_expr.clone()));
                let rest = elaborate_do_rest(ctx, actions, idx + 1, fvar)?;
                Ok(Expr::Let(
                    Name::str(name),
                    Node::new(ty_expr),
                    Node::new(val_expr),
                    Node::new(rest),
                ))
            }
        }
        oxilean_parse::DoAction::Bind(name, monadic_expr)
        | oxilean_parse::DoAction::BindTyped(name, _, monadic_expr) => {
            let m_expr = elaborate_expr(ctx, monadic_expr)?;
            if is_last {
                Ok(m_expr)
            } else {
                let bind_const = Expr::Const(Name::str("Bind.bind"), vec![]);
                let ty_meta = match &actions[idx] {
                    oxilean_parse::DoAction::BindTyped(_, ty, _) => elaborate_expr(ctx, ty)?,
                    _ => {
                        let (meta_id, meta) =
                            ctx.fresh_meta(Expr::Sort(Level::succ(Level::zero())));
                        ctx.mark_meta_origin(
                            meta_id,
                            crate::context::MetaOrigin::DoBindingType(name.clone()),
                        );
                        meta
                    }
                };
                let fvar = ctx.push_local(Name::str(name), ty_meta.clone(), None);
                let rest = elaborate_do_rest(ctx, actions, idx + 1, fvar)?;
                let callback = Expr::Lam(
                    BinderInfo::Default,
                    Name::str(name),
                    Node::new(ty_meta),
                    Node::new(rest),
                );
                Ok(Expr::App(
                    Node::new(Expr::App(Node::new(bind_const), Node::new(m_expr))),
                    Node::new(callback),
                ))
            }
        }
        oxilean_parse::DoAction::Expr(expr) => {
            let e = elaborate_expr(ctx, expr)?;
            if is_last {
                Ok(e)
            } else {
                let bind_const = Expr::Const(Name::str("Bind.bind"), vec![]);
                let rest = elaborate_do_actions(ctx, actions, idx + 1)?;
                let unit_ty = Expr::Const(Name::str("Unit"), vec![]);
                let callback = Expr::Lam(
                    BinderInfo::Default,
                    Name::str("_"),
                    Node::new(unit_ty),
                    Node::new(rest),
                );
                Ok(Expr::App(
                    Node::new(Expr::App(Node::new(bind_const), Node::new(e))),
                    Node::new(callback),
                ))
            }
        }
        oxilean_parse::DoAction::Return(expr) => {
            let e = elaborate_expr(ctx, expr)?;
            let pure_const = Expr::Const(Name::str("Pure.pure"), vec![]);
            Ok(Expr::App(Node::new(pure_const), Node::new(e)))
        }
        oxilean_parse::DoAction::BindPattern(..) | oxilean_parse::DoAction::LetPattern(..) => Err(
            ElabError::could_not_check("destructuring do item was not desugared".to_string()),
        ),
        oxilean_parse::DoAction::Unread(what) => Err(ElabError::not_elaborated(format!(
            "OxiLean does not elaborate the `do` element `{}` yet: it needs Lean's `do` \
             elaborator, which is not ported",
            what.value
        ))),
    }
}
/// Elaborate `return e` (outside of do notation).
///
/// Desugars to `Pure.pure e`.
fn elaborate_return(
    ctx: &mut ElabContext,
    inner: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    let inner_expr = elaborate_expr(ctx, inner)?;
    let pure_const = Expr::Const(Name::str("Pure.pure"), vec![]);
    Ok(Expr::App(Node::new(pure_const), Node::new(inner_expr)))
}
/// Elaborate `[a, b, c]` into `List.cons a (List.cons b (List.cons c List.nil))`.
fn elaborate_list_lit(
    ctx: &mut ElabContext,
    elems: &[Located<SurfaceExpr>],
) -> Result<Expr, ElabError> {
    let mut result = Expr::Const(Name::str("List.nil"), vec![]);
    for elem in elems.iter().rev() {
        let elem_expr = elaborate_expr(ctx, elem)?;
        let cons = Expr::Const(Name::str("List.cons"), vec![]);
        result = Expr::App(
            Node::new(Expr::App(Node::new(cons), Node::new(elem_expr))),
            Node::new(result),
        );
    }
    Ok(result)
}
/// Elaborate list literal with expected type to extract element type.
fn elaborate_list_lit_with_expected(
    ctx: &mut ElabContext,
    elems: &[Located<SurfaceExpr>],
    expected_ty: &Expr,
) -> Result<Expr, ElabError> {
    let elem_ty = if let Expr::App(f, a) = expected_ty {
        if let Expr::Const(name, _) = f.as_ref() {
            if format!("{}", name) == "List" {
                Some((**a).clone())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    let nil = if let Some(ref ety) = elem_ty {
        Expr::App(
            Node::new(Expr::Const(Name::str("List.nil"), vec![])),
            Node::new(ety.clone()),
        )
    } else {
        Expr::Const(Name::str("List.nil"), vec![])
    };
    let mut result = nil;
    for elem in elems.iter().rev() {
        let elem_expr = match &elem_ty {
            Some(ety) => elaborate_with_expected_type(ctx, elem, ety)?,
            None => elaborate_expr(ctx, elem)?,
        };
        let cons = Expr::Const(Name::str("List.cons"), vec![]);
        result = Expr::App(
            Node::new(Expr::App(Node::new(cons), Node::new(elem_expr))),
            Node::new(result),
        );
    }
    Ok(result)
}
/// Lean's expansion of the tuple `(a, b, c)`: `Prod.mk a (Prod.mk b c)` (the macro of
/// `Init/Core.lean`, `«term(_,_)»`), with the global `Prod.mk` (`_root_`: no namespace of the
/// file captures it). `None` for `()` and `(a)`.
pub(crate) fn tuple_expansion(
    span: &oxilean_parse::Span,
    elems: &[Located<SurfaceExpr>],
) -> Option<Located<SurfaceExpr>> {
    let (last, init) = elems.split_last()?;
    if init.is_empty() {
        return None;
    }
    let mut result = last.clone();
    for elem in init.iter().rev() {
        let head = Located::new(SurfaceExpr::Var("_root_.Prod.mk".to_string()), span.clone());
        let at = oxilean_parse::Span::new(
            elem.span.start,
            result.span.end,
            elem.span.line,
            elem.span.column,
        );
        let partial = Located::new(
            SurfaceExpr::App(Box::new(head), Box::new(elem.clone())),
            at.clone(),
        );
        result = Located::new(SurfaceExpr::App(Box::new(partial), Box::new(result)), at);
    }
    Some(result)
}
/// Elaborate `()` into `Unit.unit`, `(a)` into `a`, and `(a, b, …)` as Lean's expansion
/// [`tuple_expansion`] (an application of `Prod.mk` with its implicit type arguments).
fn elaborate_tuple(
    ctx: &mut ElabContext,
    span: &oxilean_parse::Span,
    elems: &[Located<SurfaceExpr>],
) -> Result<Expr, ElabError> {
    if elems.is_empty() {
        return Ok(Expr::Const(Name::str("Unit.unit"), vec![]));
    }
    match tuple_expansion(span, elems) {
        Some(app) => elaborate_expr(ctx, &app),
        None => elaborate_expr(ctx, &elems[0]),
    }
}
/// Elaborate `⟨a, b, c⟩` into a constructor application based on expected type.
///
/// Without expected type, falls back to creating a generic application.
fn elaborate_anonymous_ctor(
    ctx: &mut ElabContext,
    fields: &[Located<SurfaceExpr>],
) -> Result<Expr, ElabError> {
    // A name of a field that resolves to nothing is unknown whatever the expected type: Lean
    // reports it when it elaborates the field (`⟨hp, hpp⟩`). Other outcomes of a field depend on
    // the expected type, so they are not kept.
    for field in fields {
        if let Err(e @ ElabError::User(_)) = elaborate_expr(ctx, field) {
            if e.cert_kind() == Some(crate::verdict::CertKind::UnknownName) {
                return Err(e);
            }
        }
    }
    // Lean postpones `⟨…⟩` until its expected type is known and fails when it never is
    // ("invalid constructor ⟨...⟩, expected type must be known"); OxiLean does not postpone.
    Err(ElabError::could_not_check(
        "invalid constructor ⟨...⟩, expected type must be known".to_string(),
    ))
}
/// Elaborate `s!"hello {name}"` into string concatenation.
///
/// Each interpolation is converted to `toString` and concatenated with `String.append`.
fn elaborate_string_interp(ctx: &mut ElabContext, parts: &[StringPart]) -> Result<Expr, ElabError> {
    if parts.is_empty() {
        return Ok(Expr::Lit(oxilean_kernel::Literal::Str(String::new())));
    }
    let mut result: Option<Expr> = None;
    for part in parts {
        let part_expr = match part {
            StringPart::Literal(s) => Expr::Lit(oxilean_kernel::Literal::Str(s.clone())),
            StringPart::Interpolation(tokens) => {
                let elaborated = if tokens.is_empty() {
                    // An empty interpolation has no source of its own: an empty span (a
                    // natural hole, never a goal).
                    elaborate_hole(ctx, &oxilean_parse::Span::new(0, 0, 0, 0))?
                } else {
                    let src: String = tokens.iter().map(|t| format!("{} ", t.kind)).collect();
                    let fresh_tokens = Lexer::new(&src).tokenize();
                    let parsed = Parser::new(fresh_tokens).parse_expr().map_err(|e| {
                        ElabError::could_not_check(format!(
                            "string interpolation parse error: {}",
                            e.message()
                        ))
                    })?;
                    elaborate_expr(ctx, &parsed)?
                };
                let to_string = Expr::Const(Name::str("toString"), vec![]);
                Expr::App(Node::new(to_string), Node::new(elaborated))
            }
        };
        result = Some(match result {
            None => part_expr,
            Some(acc) => {
                let append = Expr::Const(Name::str("String.append"), vec![]);
                Expr::App(
                    Node::new(Expr::App(Node::new(append), Node::new(acc))),
                    Node::new(part_expr),
                )
            }
        });
    }
    Ok(result.unwrap_or_else(|| Expr::Lit(oxilean_kernel::Literal::Str(String::new()))))
}
/// Elaborate range expressions.
///
/// - `a..b` → `Range.mk a b`
/// - `..b` → `Range.mk 0 b`
/// - `a..` → open range starting at a
fn elaborate_range(
    ctx: &mut ElabContext,
    lo: Option<&Located<SurfaceExpr>>,
    hi: Option<&Located<SurfaceExpr>>,
) -> Result<Expr, ElabError> {
    let range_mk = Expr::Const(Name::str("Range.mk"), vec![]);
    let lo_expr = match lo {
        Some(e) => elaborate_expr(ctx, e)?,
        None => Expr::Lit(oxilean_kernel::Literal::nat(0)),
    };
    let hi_expr = match hi {
        Some(e) => elaborate_expr(ctx, e)?,
        None => {
            let (_id, meta) = ctx.fresh_meta(Expr::Const(Name::str("Nat"), vec![]));
            meta
        }
    };
    Ok(Expr::App(
        Node::new(Expr::App(Node::new(range_mk), Node::new(lo_expr))),
        Node::new(hi_expr),
    ))
}
/// Elaborate a `calc` block.
///
/// Each calc step `a rel b := proof` is chained with transitivity.
/// The overall result is a chain of transitivity proofs.
pub(super) fn elaborate_calc(
    ctx: &mut ElabContext,
    steps: &[oxilean_parse::AstCalcStep],
) -> Result<Expr, ElabError> {
    // Lean's `calc` (`Lean.Elab.Calc`): each step's proof is elaborated against the step's own
    // relation (`_` standing for the previous right-hand side), and the steps are chained by
    // the relation's transitivity. Lean finds it through `Trans` instances; OxiLean, without
    // instance resolution, chains `=` by `Eq.trans` and `↔` by `Iff.trans` (the terms Lean's
    // instances reduce to) and elaborates the chain as an ordinary application, so the implicit
    // arguments of `Eq.trans` are determined by the steps' types.
    let Some(first) = steps.first() else {
        return Err(ElabError::could_not_check("empty calc block".to_string()));
    };
    let mut chain = calc_step_term(first, None);
    let mut prev_rhs = first.rhs.clone();
    for step in &steps[1..] {
        let trans_name = match step.rel.as_str() {
            "=" => "Eq.trans",
            "↔" => "Iff.trans",
            other => {
                return Err(ElabError::not_elaborated(format!(
                    "OxiLean does not elaborate a `calc` step with the relation `{other}` yet: \
                     Lean chains it through a `Trans` instance, and OxiLean has no instance \
                     resolution"
                )))
            }
        };
        let term = calc_step_term(step, Some(&prev_rhs));
        let span = chain.span.merge(&term.span);
        let head = Located::new(SurfaceExpr::Var(trans_name.to_string()), span.clone());
        chain = Located::new(
            SurfaceExpr::App(
                Box::new(Located::new(
                    SurfaceExpr::App(Box::new(head), Box::new(chain)),
                    span.clone(),
                )),
                Box::new(term),
            ),
            span,
        );
        prev_rhs = step.rhs.clone();
    }
    elaborate_expr(ctx, &chain)
}
/// The proof of one `calc` step annotated with the step's relation: `(proof : lhs rel rhs)`,
/// the left-hand side `_` being the previous step's right-hand side.
fn calc_step_term(
    step: &oxilean_parse::AstCalcStep,
    prev_rhs: Option<&Located<SurfaceExpr>>,
) -> Located<SurfaceExpr> {
    let lhs = match (&step.lhs.value, prev_rhs) {
        (SurfaceExpr::Hole, Some(prev)) => prev.clone(),
        _ => step.lhs.clone(),
    };
    let head = match step.rel.as_str() {
        "=" => "Eq",
        "↔" => "Iff",
        "≠" => "Ne",
        "<" => "Lt",
        "≤" | "<=" => "Le",
        ">" => "Gt",
        "≥" | ">=" => "Ge",
        other => other,
    };
    let span = step.lhs.span.merge(&step.rhs.span);
    let rel = Located::new(
        SurfaceExpr::App(
            Box::new(Located::new(
                SurfaceExpr::App(
                    Box::new(Located::new(
                        SurfaceExpr::Var(head.to_string()),
                        span.clone(),
                    )),
                    Box::new(lhs),
                ),
                span.clone(),
            )),
            Box::new(step.rhs.clone()),
        ),
        span,
    );
    let proof_span = step.proof.span.clone();
    Located::new(
        SurfaceExpr::Ann(Box::new(step.proof.clone()), Box::new(rel)),
        proof_span,
    )
}
/// Try each overloaded candidate and pick the one that type-checks.
///
/// When a name resolves to multiple constants, this function elaborates
/// the expression with each candidate and returns the first one that succeeds.
#[allow(dead_code)]
pub fn resolve_overload(
    ctx: &mut ElabContext,
    candidates: &[Name],
    args: &[Located<SurfaceExpr>],
) -> Result<Expr, ElabError> {
    let mut errors = Vec::new();
    for candidate in candidates {
        let mut fun = Expr::Const(candidate.clone(), vec![]);
        let mut success = true;
        let mut elaborated_args = Vec::new();
        for arg in args {
            match elaborate_expr(ctx, arg) {
                Ok(arg_expr) => elaborated_args.push(arg_expr),
                Err(e) => {
                    errors.push((candidate.clone(), e));
                    success = false;
                    break;
                }
            }
        }
        if success {
            for arg_expr in elaborated_args {
                fun = Expr::App(Node::new(fun), Node::new(arg_expr));
            }
            return Ok(fun);
        }
    }
    if candidates.is_empty() {
        Err(ElabError::could_not_check(
            "OxiLean found no constant for this overloaded name",
        ))
    } else {
        let shown: Vec<String> = errors.iter().map(|(n, _)| format!("`{n}`")).collect();
        Err(ElabError::could_not_check(format!(
            "OxiLean could not elaborate the application with any of the {} constants of this \
             name ({}); Lean resolves names through namespaces, which OxiLean does not track yet",
            candidates.len(),
            shown.join(", ")
        )))
    }
}
/// Convert a parse `BinderKind` to a kernel `BinderInfo`.
fn convert_binder_kind(kind: &oxilean_parse::BinderKind) -> oxilean_kernel::BinderInfo {
    match kind {
        oxilean_parse::BinderKind::Default => oxilean_kernel::BinderInfo::Default,
        oxilean_parse::BinderKind::Implicit => oxilean_kernel::BinderInfo::Implicit,
        oxilean_parse::BinderKind::Instance => oxilean_kernel::BinderInfo::InstImplicit,
        oxilean_parse::BinderKind::StrictImplicit => oxilean_kernel::BinderInfo::StrictImplicit,
    }
}
/// Convert a parse `Literal` to a kernel `Literal`.
fn convert_literal(lit: oxilean_parse::Literal) -> oxilean_kernel::Literal {
    match lit {
        oxilean_parse::Literal::Nat(n) => oxilean_kernel::Literal::nat(n),
        oxilean_parse::Literal::String(s) => oxilean_kernel::Literal::Str(s),
        oxilean_parse::Literal::Char(c) => oxilean_kernel::Literal::Str(c.to_string()),
        oxilean_parse::Literal::Float(_) => oxilean_kernel::Literal::nat(0),
    }
}
/// Build a 5-argument application.
fn mk_app5(f: Expr, a1: Expr, a2: Expr, a3: Expr, a4: Expr, a5: Expr) -> Expr {
    let app1 = Expr::App(Node::new(f), Node::new(a1));
    let app2 = Expr::App(Node::new(app1), Node::new(a2));
    let app3 = Expr::App(Node::new(app2), Node::new(a3));
    let app4 = Expr::App(Node::new(app3), Node::new(a4));
    Expr::App(Node::new(app4), Node::new(a5))
}
/// Build a 2-argument application.
#[allow(dead_code)]
fn mk_app2(f: Expr, a1: Expr, a2: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::App(Node::new(f), Node::new(a1))),
        Node::new(a2),
    )
}
/// Build a 3-argument application.
#[allow(dead_code)]
fn mk_app3(f: Expr, a1: Expr, a2: Expr, a3: Expr) -> Expr {
    let app1 = Expr::App(Node::new(f), Node::new(a1));
    let app2 = Expr::App(Node::new(app1), Node::new(a2));
    Expr::App(Node::new(app2), Node::new(a3))
}
/// Elaborate an explicit application (`@f args...`), which suppresses
/// implicit argument insertion.
#[allow(dead_code)]
pub fn elaborate_explicit_app(
    ctx: &mut ElabContext,
    fun: &Located<SurfaceExpr>,
    arg: &Located<SurfaceExpr>,
) -> Result<Expr, ElabError> {
    elaborate_app(ctx, fun, arg, true)
}
