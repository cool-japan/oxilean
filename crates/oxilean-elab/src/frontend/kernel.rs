//! From an elaborated [`PendingDecl`] to the kernel [`Declaration`] that is checked.

use crate::elab_decl::PendingDecl;
use oxilean_kernel::{Declaration, ReducibilityHint};

/// The kernel declaration of `pending`.
///
/// An inductive type is declared as an axiom of its type: its constructors and recursor are not
/// added (the kernel's checked inductive path needs the parameter count and constructor types
/// in the form `oxilean_kernel::inductive::derive::add_inductive_family` takes, which the
/// declaration elaborator does not produce yet). Every pipeline before the frontend did the
/// same.
pub fn pending_to_declaration(pending: PendingDecl) -> Declaration {
    match pending {
        PendingDecl::Definition { name, ty, val, .. } => Declaration::Definition {
            name,
            univ_params: vec![],
            ty,
            val,
            hint: ReducibilityHint::Regular(0),
        },
        PendingDecl::Theorem {
            name, ty, proof, ..
        } => Declaration::Theorem {
            name,
            univ_params: vec![],
            ty,
            val: proof,
        },
        PendingDecl::Axiom { name, ty, .. } | PendingDecl::Inductive { name, ty, .. } => {
            Declaration::Axiom {
                name,
                univ_params: vec![],
                ty,
            }
        }
        PendingDecl::Opaque { name, ty, val } => Declaration::Opaque {
            name,
            univ_params: vec![],
            ty,
            val,
        },
    }
}
