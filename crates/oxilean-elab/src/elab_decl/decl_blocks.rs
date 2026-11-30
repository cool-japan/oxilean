//! Elaboration of the parts of `structure`, `class`, `class inductive`,
//! `class abbrev`, `inductive` and `alias` declarations that the parser
//! keeps since the full block grammar was added.
//!
//! The elaborator builds only a stub for a structure or class (an axiom
//! for its type), so most of the new information has nowhere to go yet.
//! Every part is either used or rejected with an explicit
//! [`DeclElabError::UnsupportedDecl`]; nothing is silently dropped:
//!
//! - used: field binders (folded into the field type), several names in
//!   one field group, an explicit result sort of a structure, constructor
//!   binders and a constructor without a type (`| c (x : A)` has type
//!   `∀ (x : A), I params`), `alias new := old` for a constant `old` of the
//!   environment (a definition `new := old` with the type of `old`);
//! - rejected: structure / class parameters, parents written with
//!   arguments or a projection name, an explicit constructor name,
//!   `private` / `protected`, non-explicit fields, default-value overrides
//!   without a type, `deriving` clauses, an inductive without a result
//!   type, `class abbrev`, the iff form of `alias`, and an `alias` whose
//!   target is not in the environment.
//!
//! The parts that the stubs ignored before (the parents written as plain
//! names, the fields of a class) are still ignored, so the old forms
//! elaborate as before.

use crate::context::ElabContext;
use crate::elaborate::elaborate_expr;
use oxilean_kernel::{Environment, Expr, Level, Name};
use oxilean_parse::{
    AliasNames, AttributeKind, Binder, BinderKind, Constructor, DeclModifier, FieldDecl, Located,
    StructCtor, StructParent, SurfaceExpr,
};

use super::functions::{register_univ_params_ctx, sort_level_of_type};
use super::types::{DeclElabError, PendingDecl};

/// An [`DeclElabError::UnsupportedDecl`] for `what` in declaration `name`.
fn unsupported(what: &str, name: &str) -> DeclElabError {
    DeclElabError::UnsupportedDecl(format!("{} are not supported yet (in '{}')", what, name))
}

/// Whether `parent` is written as a plain (possibly dotted) name without a
/// projection name: the only parent form the old parser accepted.
fn is_plain_parent(parent: &StructParent) -> bool {
    parent.proj_name.is_none()
        && matches!(
            parent.ty.value,
            SurfaceExpr::Var(_) | SurfaceExpr::Proj(_, _)
        )
}

/// The header parts shared by `structure` and `class`.
pub(super) struct BlockHeader<'a> {
    /// `"structure"` or `"class"`.
    pub(super) keyword: &'a str,
    /// Declaration name.
    pub(super) name: &'a str,
    /// Parameters.
    pub(super) params: &'a [Binder],
    /// Parents.
    pub(super) extends: &'a [StructParent],
    /// Explicit constructor.
    pub(super) ctor: Option<&'a StructCtor>,
    /// `deriving` classes.
    pub(super) deriving: &'a [String],
}

/// Reject the header parts the stubs cannot represent.
pub(super) fn check_block_header(header: &BlockHeader<'_>) -> Result<(), DeclElabError> {
    let name = header.name;
    if !header.params.is_empty() {
        return Err(unsupported(&format!("{} parameters", header.keyword), name));
    }
    if !header.extends.iter().all(is_plain_parent) {
        return Err(unsupported(
            &format!(
                "{} parents with arguments or a projection name",
                header.keyword
            ),
            name,
        ));
    }
    if header.ctor.is_some() {
        return Err(unsupported(
            &format!("explicit {} constructor names", header.keyword),
            name,
        ));
    }
    if !header.deriving.is_empty() {
        return Err(unsupported("deriving clauses", name));
    }
    Ok(())
}

/// Reject a `private` / `protected` modifier.
fn check_modifier(
    modifier: Option<&DeclModifier>,
    what: &str,
    name: &str,
) -> Result<(), DeclElabError> {
    match modifier {
        Some(m) => Err(unsupported(&format!("{} {}", m.keyword(), what), name)),
        None => Ok(()),
    }
}

/// The type of every field of a structure, after the checks; one entry per
/// name of a field group.
fn field_types<'a>(
    name: &str,
    fields: &'a [FieldDecl],
) -> Result<Vec<(&'a str, Located<SurfaceExpr>)>, DeclElabError> {
    let mut out = Vec::new();
    for field in fields {
        check_modifier(field.modifier.as_ref(), "fields", name)?;
        if field.binder_kind != BinderKind::Default {
            return Err(unsupported("implicit and instance fields", name));
        }
        let ty = field
            .full_type()
            .ok_or_else(|| unsupported("default-value overrides without a type", name))?;
        for field_name in &field.names {
            out.push((field_name.as_str(), ty.clone()));
        }
    }
    Ok(out)
}

/// Elaborate a `structure` to its stub: an axiom whose type is the sort of
/// the structure, either the written result sort or the maximum of the
/// field sorts (as before).
pub(super) fn elaborate_structure(
    env: &Environment,
    header: &BlockHeader<'_>,
    univ_params: &[String],
    ty: Option<&Located<SurfaceExpr>>,
    fields: &[FieldDecl],
) -> Result<PendingDecl, DeclElabError> {
    check_block_header(header)?;
    let name = header.name;
    let fields = field_types(name, fields)?;
    let mut ctx = ElabContext::new(env);
    register_univ_params_ctx(&mut ctx, univ_params);
    let mut max_field_level = Level::zero();
    for (field_name, field_ty) in &fields {
        if let Ok(field_ty) = elaborate_expr(&mut ctx, field_ty) {
            let field_sort = sort_level_of_type(&field_ty, univ_params);
            max_field_level = Level::max(max_field_level, field_sort);
            ctx.push_hypothesis(Name::str(*field_name), field_ty);
        }
    }
    let sort = match ty {
        Some(ty) => elaborate_expr(&mut ctx, ty)?,
        None => {
            let level = if max_field_level == Level::zero() {
                match univ_params.first() {
                    Some(first) => Level::param(Name::str(first)),
                    None => Level::succ(Level::zero()),
                }
            } else {
                max_field_level
            };
            Expr::Sort(level)
        }
    };
    Ok(PendingDecl::Axiom {
        name: Name::str(name),
        ty: sort,
        attrs: vec![],
    })
}

/// Reject the parts of a class whose stub cannot represent them: the
/// header parts and a result sort (the class stub is always `Type`).
pub(super) fn check_class(
    header: &BlockHeader<'_>,
    ty: Option<&Located<SurfaceExpr>>,
) -> Result<(), DeclElabError> {
    check_block_header(header)?;
    if ty.is_some() {
        return Err(unsupported("class result sorts", header.name));
    }
    Ok(())
}

/// The written result type of an inductive, or an explicit error.
pub(super) fn inductive_result_type<'a>(
    name: &str,
    ty: Option<&'a Located<SurfaceExpr>>,
    deriving: &[String],
) -> Result<&'a Located<SurfaceExpr>, DeclElabError> {
    if !deriving.is_empty() {
        return Err(unsupported("deriving clauses", name));
    }
    ty.ok_or_else(|| unsupported("inductive types without a result type", name))
}

/// The type of a constructor of inductive `ind_name`: its binders folded
/// over its written type, or over `ind_name params` when no type is
/// written.
pub(super) fn constructor_type(
    ind_name: &str,
    params: &[Binder],
    ctor: &Constructor,
    span: &oxilean_parse::Span,
) -> Result<Located<SurfaceExpr>, DeclElabError> {
    check_modifier(ctor.modifier.as_ref(), "constructors", ind_name)?;
    Ok(ctor.full_type(ind_name, params, span))
}

/// Elaborate `alias new := old`: a definition `new := old` with the type
/// and universe parameters of `old`, which must be in the environment.
pub(super) fn elaborate_alias(
    env: &Environment,
    names: &AliasNames,
    target: &str,
) -> Result<PendingDecl, DeclElabError> {
    let new_name = match names {
        AliasNames::Single(name) => name,
        AliasNames::Iff { .. } => {
            return Err(unsupported("iff aliases (`alias ⟨mp, mpr⟩ := h`)", target));
        }
    };
    let target_name = Name::from_str(target);
    let (ty, level_params) = if let Some(info) = env.find(&target_name) {
        (info.ty().clone(), info.level_params().to_vec())
    } else if let Some(decl) = env.get(&target_name) {
        (decl.ty().clone(), decl.univ_params().to_vec())
    } else {
        return Err(DeclElabError::ElabError(format!(
            "alias '{}': unknown constant '{}'",
            new_name, target
        )));
    };
    let levels = level_params.into_iter().map(Level::param).collect();
    Ok(PendingDecl::Definition {
        name: Name::from_str(new_name),
        ty,
        val: Expr::Const(target_name, levels),
        attrs: vec![],
    })
}

/// `pending` with `attr` added to its attributes: a `class inductive` gets
/// the attribute the `class` stub carries.
pub(super) fn with_attr(mut pending: PendingDecl, attr: AttributeKind) -> PendingDecl {
    match &mut pending {
        PendingDecl::Definition { attrs, .. }
        | PendingDecl::Theorem { attrs, .. }
        | PendingDecl::Axiom { attrs, .. }
        | PendingDecl::Inductive { attrs, .. } => attrs.push(attr),
        // An opaque constant carries no attributes.
        PendingDecl::Opaque { .. } => {}
    }
    pending
}
