//! Declaration signatures: the binders written before the colon
//! (`theorem t (n : Nat) : P n := v`).
//!
//! Elaboration does not treat them specially yet: they are folded into the
//! type (as a Pi) and into the value (as a lambda) first, with
//! [`Decl::full_type`] and [`Decl::full_value`], and the folded declaration
//! goes through the existing code. `theorem t (n : Nat) : P n := v` thus
//! elaborates exactly as `theorem t : ∀ (n : Nat), P n := fun (n : Nat) => v`.
//! An untyped binder is folded with a hole as its type.

use oxilean_parse::{Decl, Located, SurfaceExpr};

/// `folded` (the binders `binders` folded over a written type or value) with its range widened
/// to start at the first binder's type: the folded node stands for the whole signature, so an
/// error that leaves a binder's type stays at that type (see `crate::elaborate::error_span`:
/// a record outside the node that passes the error on would be replaced by the node).
fn widened(
    mut folded: Located<SurfaceExpr>,
    binders: &[oxilean_parse::Binder],
) -> Located<SurfaceExpr> {
    if let Some(first) = binders
        .iter()
        .filter_map(|b| b.ty.as_ref())
        .min_by_key(|t| t.span.start)
    {
        if first.span.start < folded.span.start {
            folded.span.start = first.span.start;
            folded.span.line = first.span.line;
            folded.span.column = first.span.column;
        }
    }
    folded
}

/// The declaration with the binders of its signature folded into its type
/// and value; `None` when it has no such binders (nothing to fold).
pub(super) fn folded_signature(decl: &Decl) -> Option<Decl> {
    let binders = decl.signature_binders();
    if binders.is_empty() {
        return None;
    }
    let full_type = || decl.full_type().map(|t| widened(t, binders));
    let full_value = || decl.full_value().map(|v| widened(v, binders));
    match decl {
        Decl::Axiom {
            name,
            univ_params,
            attrs,
            ..
        } => Some(Decl::Axiom {
            name: name.clone(),
            univ_params: univ_params.clone(),
            binders: vec![],
            ty: full_type()?,
            attrs: attrs.clone(),
        }),
        Decl::Definition {
            name,
            univ_params,
            where_clauses,
            attrs,
            ..
        } => Some(Decl::Definition {
            name: name.clone(),
            univ_params: univ_params.clone(),
            binders: vec![],
            ty: full_type(),
            val: full_value()?,
            where_clauses: where_clauses.clone(),
            attrs: attrs.clone(),
        }),
        Decl::Theorem {
            name,
            univ_params,
            where_clauses,
            attrs,
            ..
        } => Some(Decl::Theorem {
            name: name.clone(),
            univ_params: univ_params.clone(),
            binders: vec![],
            ty: full_type()?,
            proof: full_value()?,
            where_clauses: where_clauses.clone(),
            attrs: attrs.clone(),
        }),
        Decl::InstanceDecl {
            name,
            univ_params,
            priority,
            class_name,
            defs,
            ..
        } => Some(Decl::InstanceDecl {
            name: name.clone(),
            univ_params: univ_params.clone(),
            binders: vec![],
            priority: priority.clone(),
            class_name: class_name.clone(),
            ty: full_type()?,
            val: full_value(),
            defs: defs.clone(),
        }),
        // The parameters of the block declarations are elaborated by their
        // own code.
        _ => None,
    }
}
