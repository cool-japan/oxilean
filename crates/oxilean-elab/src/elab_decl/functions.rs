//! Auto-generated module
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use crate::context::ElabContext;
use crate::derive::{ConstructorInfo, DerivableClass, Deriver, TypeInfo};
use crate::elaborate::binders::close_binder;
use crate::elaborate::{elaborate_expr, elaborate_with_expected_type, ElabError};
use crate::infer::TypeInferencer;
use oxilean_kernel::Node;
use oxilean_kernel::{BinderInfo, Environment, Expr, Level, Name};
use oxilean_parse::{AttributeKind, Binder, Decl, Located, SurfaceExpr, WhereClause};

use super::decl_blocks;
use super::finish::{finish_inferred_type, finish_term};
use super::not_elaborated::structure_like_outcome;
use super::signatures;
use super::types::{
    DeclElabError, DeclElaborator, DeclFilter, DeclPipeline, DeclRepository, DeclStats,
    DeclValidator, NamespaceManager, PendingDecl, ProcessedAttrs, ValidationError,
    ValidationWarning,
};
use crate::elaborate::binders::meta_solutions;

/// Process an attribute list into structured flags.
#[allow(dead_code)]
pub fn process_attributes(attrs: &[AttributeKind]) -> ProcessedAttrs {
    let mut result = ProcessedAttrs::default();
    for attr in attrs {
        match attr {
            AttributeKind::Simp => result.is_simp = true,
            AttributeKind::Ext => result.is_ext = true,
            AttributeKind::Instance => result.is_instance = true,
            AttributeKind::Reducible => result.is_reducible = true,
            AttributeKind::Irreducible => result.is_irreducible = true,
            AttributeKind::Inline => result.is_inline = true,
            AttributeKind::NoInline => {}
            AttributeKind::SpecializeAttr => result.is_specialize = true,
            AttributeKind::Custom(name) => result.custom.push(name.clone()),
        }
    }
    result
}
/// Elaborate a top-level declaration into a pending declaration.
///
/// This is the main entry point for declaration elaboration. It dispatches
/// to specialized functions based on the declaration kind.
///
/// The binders of a declaration signature (`theorem t (n : Nat) : P n`) are
/// folded into its type and value first (see `signatures`).
pub fn elaborate_decl(env: &Environment, decl: &Decl) -> Result<PendingDecl, DeclElabError> {
    if let Some(folded) = signatures::folded_signature(decl) {
        return elaborate_decl(env, &folded);
    }
    match decl {
        Decl::Definition {
            name,
            univ_params,
            binders: _,
            ty,
            val,
            where_clauses,
            attrs,
        } => {
            let pending = elaborate_definition(
                env,
                name,
                univ_params,
                ty.as_ref(),
                val,
                where_clauses,
                attrs,
            )?;
            // `opaque name : T := v` is checked like a definition but its
            // value stays hidden from definitional unfolding.
            match pending {
                PendingDecl::Definition { name, ty, val, .. } if decl.is_opaque() => {
                    Ok(PendingDecl::Opaque { name, ty, val })
                }
                other => Ok(other),
            }
        }
        Decl::Theorem {
            name,
            univ_params,
            binders: _,
            ty,
            proof,
            where_clauses,
            attrs,
        } => elaborate_theorem(env, name, univ_params, ty, proof, where_clauses, attrs),
        Decl::Axiom {
            name,
            univ_params,
            binders: _,
            ty,
            attrs,
        } => elaborate_axiom(env, name, univ_params, ty, attrs),
        // D3: `inductive`, `structure`, `class`, `instance`, `deriving instance` and `mutual`
        // are named outcomes; nothing of them is added (see `not_elaborated`).
        Decl::Inductive { .. }
        | Decl::Structure { .. }
        | Decl::ClassDecl { .. }
        | Decl::InstanceDecl { .. }
        | Decl::Derive { .. }
        | Decl::Mutual { .. } => Err(structure_like_outcome(decl, None).unwrap_or_else(|| {
            DeclElabError::not_elaborated("OxiLean does not elaborate this declaration yet")
        })),
        Decl::ClassAbbrev { name, .. } => Err(DeclElabError::not_elaborated(format!(
            "OxiLean does not elaborate `class abbrev` yet (in '{name}')"
        ))),
        Decl::Alias { names, target } => decl_blocks::elaborate_alias(env, names, target),
        Decl::Import { path } => Err(DeclElabError::not_elaborated(format!(
            "OxiLean does not load imports yet (`import {}`): it has its own prelude only",
            path.join(".")
        ))),
        Decl::NotationDecl { .. } => Ok(PendingDecl::Axiom {
            name: Name::str("notation_axiom"),
            ty: Expr::Sort(Level::zero()),
            attrs: vec![],
        }),
        // `universe u` declares universe variables, no constant (the final pipeline handles it
        // in its scope).
        Decl::Universe { .. } => Err(DeclElabError::not_elaborated(
            "the `universe` command declares nothing".to_string(),
        )),
        Decl::Namespace { name, decls } => {
            if decls.is_empty() {
                return Err(DeclElabError::not_elaborated(format!(
                    "empty namespace '{}'",
                    name
                )));
            }
            let first = &decls[0].value;
            let pending = elaborate_decl(env, first)?;
            Ok(prefix_name(pending, name))
        }
        Decl::SectionDecl { name, decls } => {
            if decls.is_empty() {
                return Err(DeclElabError::not_elaborated(format!(
                    "empty section '{}'",
                    name
                )));
            }
            elaborate_decl(env, &decls[0].value)
        }
        Decl::Variable { binders } => {
            if binders.is_empty() {
                return Err(DeclElabError::not_elaborated(
                    "variable declaration with no binders".to_string(),
                ));
            }
            let binder = &binders[0];
            let mut ctx = ElabContext::new(env);
            let ty = crate::elaborate::term_info::with_builder(&mut ctx, |ctx| match &binder.ty {
                Some(ty_expr) => elaborate_expr(ctx, ty_expr),
                None => Ok(Expr::Sort(Level::zero())),
            })?;
            Ok(PendingDecl::Axiom {
                name: Name::str(&binder.name),
                ty,
                attrs: vec![],
            })
        }
        Decl::Open { .. } => Ok(PendingDecl::Axiom {
            name: Name::str("open_axiom"),
            ty: Expr::Sort(Level::zero()),
            attrs: vec![],
        }),
        Decl::Attribute { decl, .. } => elaborate_decl(env, &decl.value),
        // Commands that declare nothing: the final pipeline handles them in its scope
        // (`frontend::commands`); one declaration alone has no scope to change.
        Decl::AttributeCommand { .. } => Err(DeclElabError::not_elaborated(
            "the `attribute` command declares nothing".to_string(),
        )),
        Decl::Include { omit, .. } => Err(DeclElabError::not_elaborated(format!(
            "the `{}` command declares nothing",
            if *omit { "omit" } else { "include" }
        ))),
        // `#check e`: the term, elaborated and finished, with the type OxiLean's kernel infers
        // for it (Lean's `elabCheckCore` type-checks the term before it answers). It declares
        // nothing: the frontend prints the answer and adds nothing to the environment.
        Decl::HashCmd { cmd, arg } => {
            let mut ctx = ElabContext::new(env);
            let _elab = crate::elaborate::term_info::with_builder(&mut ctx, |ctx| {
                elaborate_expr(ctx, arg)
            })?;
            Err(DeclElabError::not_elaborated(format!(
                "#{} is a command, not a declaration",
                cmd
            )))
        }
    }
}
/// The term of `#check arg` (Lean's `elabCheckCore`): its value, with every metavariable
/// solved, and its type as the kernel infers it. `#check` declares nothing: the caller shows
/// the answer and adds nothing to the environment ([`elaborate_decl`] refuses every
/// `#`-command).
pub fn elaborate_check_term(
    env: &Environment,
    arg: &Located<SurfaceExpr>,
) -> Result<(Expr, Expr), DeclElabError> {
    let mut ctx = ElabContext::new(env);
    let val = crate::elaborate::term_info::with_builder(
        &mut ctx,
        |ctx| -> Result<Expr, DeclElabError> {
            let term = elaborate_expr(ctx, arg)?;
            finish_term(ctx, "#check", "term", &term)
        },
    )?;
    let ty = oxilean_kernel::TypeChecker::new(env)
        .infer_type(&val)
        .map_err(|e| {
            DeclElabError::Limit(crate::verdict::Limit::new(
                crate::verdict::LimitKind::KernelRejected,
                format!(
                    "its kernel rejected the term ({})",
                    crate::verdict::kernel_reason(&e)
                ),
            ))
        })?;
    Ok((val, ty))
}
/// Elaborate a definition declaration.
#[allow(clippy::too_many_arguments)]
fn elaborate_definition(
    env: &Environment,
    name: &str,
    univ_params: &[String],
    ty_opt: Option<&Located<SurfaceExpr>>,
    val: &Located<SurfaceExpr>,
    where_clauses: &[WhereClause],
    attrs: &[AttributeKind],
) -> Result<PendingDecl, DeclElabError> {
    let mut ctx = ElabContext::new(env);
    let terms = crate::elaborate::term_info::with_builder(
        &mut ctx,
        |ctx| -> Result<Result<PendingDecl, Expr>, DeclElabError> {
            register_univ_params_ctx(ctx, univ_params);
            let where_defs = elaborate_where_clauses(ctx, where_clauses)?;
            if let Some(ty_surf) = ty_opt {
                // The type first, then the value against it (as Lean does): binders without a
                // type and implicit arguments learn from the expected type.
                let ty_expr = elaborate_expr(ctx, ty_surf)?;
                let val_expr = crate::elaborate::mismatch::elaborate_body(ctx, val, &ty_expr)?;
                let val_expr = inline_where_defs(ctx, &where_defs, &val_expr);
                return Ok(Ok(PendingDecl::Definition {
                    name: Name::str(name),
                    ty: finish_term(ctx, name, "type", &ty_expr)?,
                    val: finish_term(ctx, name, "value", &val_expr)?,
                    attrs: attrs.to_vec(),
                }));
            }
            let val_expr = elaborate_expr(ctx, val)?;
            let val_expr = inline_where_defs(ctx, &where_defs, &val_expr);
            Ok(Err(finish_term(ctx, name, "value", &val_expr)?))
        },
    )?;
    // Without a written type, the value's type is inferred (after the recording is detached:
    // the type inferencer keeps the context borrowed).
    let val_expr = match terms {
        Ok(pending) => return Ok(pending),
        Err(val_expr) => val_expr,
    };
    // The type inferencer keeps the context borrowed, so the solutions are taken first.
    let solutions = meta_solutions(&ctx);
    let (_fb_id, fallback_meta) = ctx.fresh_meta(Expr::Sort(Level::zero()));
    let inferred = {
        let mut inferencer = TypeInferencer::new(&mut ctx);
        inferencer.infer(&val_expr).ok()
    };
    let ty_expr = finish_inferred_type(env, name, inferred.unwrap_or(fallback_meta), &solutions)?;
    Ok(PendingDecl::Definition {
        name: Name::str(name),
        ty: ty_expr,
        val: val_expr,
        attrs: attrs.to_vec(),
    })
}
/// Elaborate a theorem declaration.
#[allow(clippy::too_many_arguments)]
fn elaborate_theorem(
    env: &Environment,
    name: &str,
    univ_params: &[String],
    ty: &Located<SurfaceExpr>,
    proof: &Located<SurfaceExpr>,
    where_clauses: &[WhereClause],
    attrs: &[AttributeKind],
) -> Result<PendingDecl, DeclElabError> {
    let mut ctx = ElabContext::new(env);
    crate::elaborate::term_info::with_builder(
        &mut ctx,
        |ctx| -> Result<PendingDecl, DeclElabError> {
            register_univ_params_ctx(ctx, univ_params);
            let where_defs = elaborate_where_clauses(ctx, where_clauses)?;
            let ty_expr = elaborate_expr(ctx, ty)?;
            crate::elaborate::term_info::end_section_header(ctx);
            let proof_expr = crate::elaborate::mismatch::elaborate_body(ctx, proof, &ty_expr)?;
            let proof_expr = inline_where_defs(ctx, &where_defs, &proof_expr);
            Ok(PendingDecl::Theorem {
                name: Name::str(name),
                ty: finish_term(ctx, name, "type", &ty_expr)?,
                proof: finish_term(ctx, name, "proof", &proof_expr)?,
                attrs: attrs.to_vec(),
            })
        },
    )
}
/// Elaborate an axiom declaration.
fn elaborate_axiom(
    env: &Environment,
    name: &str,
    univ_params: &[String],
    ty: &Located<SurfaceExpr>,
    attrs: &[AttributeKind],
) -> Result<PendingDecl, DeclElabError> {
    let mut ctx = ElabContext::new(env);
    crate::elaborate::term_info::with_builder(
        &mut ctx,
        |ctx| -> Result<PendingDecl, DeclElabError> {
            register_univ_params_ctx(ctx, univ_params);
            let ty_expr = elaborate_expr(ctx, ty)?;
            validate_axiom_type(&ty_expr)?;
            Ok(PendingDecl::Axiom {
                name: Name::str(name),
                ty: finish_term(ctx, name, "type", &ty_expr)?,
                attrs: attrs.to_vec(),
            })
        },
    )
}
/// Validate that an expression is a valid axiom type.
fn validate_axiom_type(ty: &Expr) -> Result<(), DeclElabError> {
    match ty {
        Expr::Sort(_)
        | Expr::Pi(_, _, _, _)
        | Expr::Const(_, _)
        | Expr::App(_, _)
        | Expr::FVar(_) => Ok(()),
        _ => Ok(()),
    }
}
/// Elaborate where clauses and add them to the context as local definitions.
///
/// Each where clause `where f x := e` creates a local let-binding in scope.
/// Returns the elaborated where definitions as (name, type, value) triples.
fn elaborate_where_clauses(
    ctx: &mut ElabContext,
    clauses: &[WhereClause],
) -> Result<Vec<WhereDef>, DeclElabError> {
    let mut results = Vec::new();
    for clause in clauses {
        let clause_ty = if let Some(ty_surf) = &clause.ty {
            elaborate_expr(ctx, ty_surf)?
        } else {
            let (_id, meta) = ctx.fresh_meta(Expr::Sort(Level::zero()));
            meta
        };
        let val_expr = if clause.params.is_empty() {
            elaborate_expr(ctx, &clause.val)?
        } else {
            elaborate_where_body(ctx, &clause.params, &clause.val)?
        };
        let full_ty = if clause.params.is_empty() {
            clause_ty
        } else {
            build_pi_from_binders(ctx, &clause.params, &clause_ty)?
        };
        let name = Name::str(&clause.name);
        let fvar = ctx.push_local(name.clone(), full_ty.clone(), Some(val_expr.clone()));
        results.push(WhereDef {
            fvar,
            val: val_expr,
        });
    }
    Ok(results)
}

/// A `where` function of a declaration, while the declaration's body is elaborated: the local
/// it is bound to and its value.
pub(super) struct WhereDef {
    fvar: oxilean_kernel::FVarId,
    val: Expr,
}

/// `expr` (elaborated with the `where` functions as let-bound locals) with every use of them
/// replaced by their values, innermost first: the declaration's term must be closed.
pub(super) fn inline_where_defs(ctx: &ElabContext, defs: &[WhereDef], expr: &Expr) -> Expr {
    defs.iter().rev().fold(expr.clone(), |acc, def| {
        let body = close_binder(ctx, def.fvar, &acc);
        oxilean_kernel::instantiate(&body, &def.val)
    })
}
/// Build a lambda abstraction from binders and body.
fn elaborate_where_body(
    ctx: &mut ElabContext,
    binders: &[Binder],
    body: &Located<SurfaceExpr>,
) -> Result<Expr, DeclElabError> {
    if binders.is_empty() {
        return Ok(elaborate_expr(ctx, body)?);
    }
    let binder = &binders[0];
    let ty = if let Some(ty_surf) = &binder.ty {
        let t = elaborate_expr(ctx, ty_surf)?;
        ctx.mark_binder_type(&t, &binder.name);
        t
    } else {
        let (meta_id, meta) = ctx.fresh_meta(Expr::Sort(Level::zero()));
        ctx.mark_meta_origin(
            meta_id,
            crate::context::MetaOrigin::BinderType(binder.name.clone()),
        );
        meta
    };
    let fvar = ctx.push_local(Name::str(&binder.name), ty.clone(), None);
    let inner = elaborate_where_body(ctx, &binders[1..], body).map(|e| close_binder(ctx, fvar, &e));
    ctx.pop_local();
    let inner = inner?;
    Ok(Expr::Lam(
        convert_binder_kind_local(&binder.info),
        Name::str(&binder.name),
        Node::new(ty),
        Node::new(inner),
    ))
}
/// Build a Pi type from binders and result type.
fn build_pi_from_binders(
    ctx: &mut ElabContext,
    binders: &[Binder],
    result_ty: &Expr,
) -> Result<Expr, DeclElabError> {
    if binders.is_empty() {
        return Ok(result_ty.clone());
    }
    // The binder types are elaborated in order, each with the earlier binders in scope; the
    // result type (elaborated by the caller) cannot mention them, so it is closed as it is.
    let mut opened = Vec::new();
    let mut failure = None;
    for binder in binders {
        let ty = if let Some(ty_surf) = &binder.ty {
            match elaborate_expr(ctx, ty_surf) {
                Ok(t) => {
                    ctx.mark_binder_type(&t, &binder.name);
                    t
                }
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        } else {
            let (meta_id, meta) = ctx.fresh_meta(Expr::Sort(Level::zero()));
            ctx.mark_meta_origin(
                meta_id,
                crate::context::MetaOrigin::BinderType(binder.name.clone()),
            );
            meta
        };
        let fvar = ctx.push_local(Name::str(&binder.name), ty.clone(), None);
        opened.push((binder, ty, fvar));
    }
    let mut result = result_ty.clone();
    for (binder, ty, fvar) in opened.into_iter().rev() {
        result = Expr::Pi(
            convert_binder_kind_local(&binder.info),
            Name::str(&binder.name),
            Node::new(ty),
            Node::new(close_binder(ctx, fvar, &result)),
        );
        ctx.pop_local();
    }
    match failure {
        Some(e) => Err(e.into()),
        None => Ok(result),
    }
}
/// Register universe parameters in an elaboration context.
#[allow(dead_code)]
pub(super) fn register_univ_params_ctx(ctx: &mut ElabContext, params: &[String]) {
    for p in params {
        ctx.push_univ_param(Name::str(p));
    }
}
/// Convert parse BinderKind to kernel BinderInfo (local version).
fn convert_binder_kind_local(kind: &oxilean_parse::BinderKind) -> oxilean_kernel::BinderInfo {
    match kind {
        oxilean_parse::BinderKind::Default => oxilean_kernel::BinderInfo::Default,
        oxilean_parse::BinderKind::Implicit => oxilean_kernel::BinderInfo::Implicit,
        oxilean_parse::BinderKind::Instance => oxilean_kernel::BinderInfo::InstImplicit,
        oxilean_parse::BinderKind::StrictImplicit => oxilean_kernel::BinderInfo::StrictImplicit,
    }
}
/// Prefix a pending declaration's name with a namespace.
/// `decl` with its name (and nothing else) moved into the namespace `ns`.
pub(crate) fn prefix_name(decl: PendingDecl, ns: &str) -> PendingDecl {
    let prefix = |n: &Name| Name::str(format!("{}.{}", ns, n));
    match decl {
        PendingDecl::Definition {
            name,
            ty,
            val,
            attrs,
        } => PendingDecl::Definition {
            name: prefix(&name),
            ty,
            val,
            attrs,
        },
        PendingDecl::Theorem {
            name,
            ty,
            proof,
            attrs,
        } => PendingDecl::Theorem {
            name: prefix(&name),
            ty,
            proof,
            attrs,
        },
        PendingDecl::Axiom { name, ty, attrs } => PendingDecl::Axiom {
            name: prefix(&name),
            ty,
            attrs,
        },
        PendingDecl::Inductive {
            name,
            ty,
            ctors,
            attrs,
        } => PendingDecl::Inductive {
            name: prefix(&name),
            ty,
            ctors,
            attrs,
        },
        PendingDecl::Opaque { name, ty, val } => PendingDecl::Opaque {
            name: prefix(&name),
            ty,
            val,
        },
    }
}
#[cfg(test)]
mod tests;
/// Check whether an expression contains a sorry: an application of the axiom `sorryAx` (the
/// only form the elaborator makes, see [`crate::admit`]).
#[allow(dead_code)]
pub fn expr_contains_sorry(expr: &Expr) -> bool {
    match expr {
        Expr::Const(n, _) => n == &oxilean_kernel::Name::str("sorryAx"),
        Expr::App(f, a) => expr_contains_sorry(f) || expr_contains_sorry(a),
        Expr::Lam(_, _, ty, body) | Expr::Pi(_, _, ty, body) => {
            expr_contains_sorry(ty) || expr_contains_sorry(body)
        }
        Expr::Let(_, ty, val, body) => {
            expr_contains_sorry(ty) || expr_contains_sorry(val) || expr_contains_sorry(body)
        }
        Expr::Proj(_, _, inner) => expr_contains_sorry(inner),
        _ => false,
    }
}
#[cfg(test)]
mod elab_decl_extra_tests;
