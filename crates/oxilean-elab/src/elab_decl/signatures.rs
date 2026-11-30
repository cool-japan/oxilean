//! Declaration signatures: the binders written before the colon
//! (`theorem t (n : Nat) : P n := v`).
//!
//! Elaboration does not treat them specially yet: they are folded into the
//! type (as a Pi) and into the value (as a lambda) first, with
//! [`Decl::full_type`] and [`Decl::full_value`], and the folded declaration
//! goes through the existing code. `theorem t (n : Nat) : P n := v` thus
//! elaborates exactly as `theorem t : ∀ (n : Nat), P n := fun (n : Nat) => v`.
//! An untyped binder is folded with a hole as its type.

use oxilean_parse::Decl;

/// The declaration with the binders of its signature folded into its type
/// and value; `None` when it has no such binders (nothing to fold).
pub(super) fn folded_signature(decl: &Decl) -> Option<Decl> {
    if decl.signature_binders().is_empty() {
        return None;
    }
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
            ty: decl.full_type()?,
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
            ty: decl.full_type(),
            val: decl.full_value()?,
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
            ty: decl.full_type()?,
            proof: decl.full_value()?,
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
            ty: decl.full_type()?,
            val: decl.full_value(),
            defs: defs.clone(),
        }),
        // The parameters of the block declarations are elaborated by their
        // own code.
        _ => None,
    }
}
