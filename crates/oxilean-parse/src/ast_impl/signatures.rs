//! Declaration signatures: the binders written between a declaration's
//! name and its colon.
//!
//! `theorem foo {α : Type} [Monoid α] (x : α) : x * 1 = x := v` keeps its
//! binders in the `binders` field of [`Decl::Theorem`] exactly as written;
//! the same holds for `def`, `abbrev`, `opaque`, `axiom`, `example` and
//! `instance` (and the `params` of `structure`, `class` and `inductive`).
//! Nothing is desugared at parse time. Consumers that want "the type of the
//! declaration" or "the value of the declaration" as one term use the
//! folded forms of this module:
//!
//! - [`Decl::full_type`]: the binders folded over the written type as a Pi,
//!   `∀ {α : Type} [_ : Monoid α] (x : α), x * 1 = x`;
//! - [`Decl::full_value`]: the binders folded over the value as a lambda,
//!   `fun {α : Type} [_ : Monoid α] (x : α) => v`.
//!
//! In both, an untyped binder (`(x)`, `{n}`, a bare `x`) gets a hole `_` as
//! its type, which is what Lean elaborates it as.

use super::types::{Binder, Decl, Located, SurfaceExpr};

/// The binders with every missing type replaced by a hole located at `at`.
fn with_hole_types(binders: &[Binder], at: &Located<SurfaceExpr>) -> Vec<Binder> {
    binders
        .iter()
        .map(|binder| match &binder.ty {
            Some(_) => binder.clone(),
            None => Binder {
                ty: Some(Box::new(Located::new(SurfaceExpr::Hole, at.span.clone()))),
                ..binder.clone()
            },
        })
        .collect()
}

/// `∀ binders, body` (just `body` without binders); untyped binders get a
/// hole as their type.
pub fn pi_telescope(binders: &[Binder], body: Located<SurfaceExpr>) -> Located<SurfaceExpr> {
    if binders.is_empty() {
        return body;
    }
    let span = body.span.clone();
    let binders = with_hole_types(binders, &body);
    Located::new(SurfaceExpr::Pi(binders, Box::new(body)), span)
}

/// `fun binders => body` (just `body` without binders); untyped binders get
/// a hole as their type.
pub fn lam_telescope(binders: &[Binder], body: Located<SurfaceExpr>) -> Located<SurfaceExpr> {
    if binders.is_empty() {
        return body;
    }
    let span = body.span.clone();
    let binders = with_hole_types(binders, &body);
    Located::new(SurfaceExpr::Lam(binders, Box::new(body)), span)
}

impl Decl {
    /// The binders written between the declaration's name and its colon:
    /// the `binders` of an axiom, definition, theorem or instance, the
    /// `params` of a structure, class, class abbreviation or inductive type.
    /// Empty for every other declaration.
    pub fn signature_binders(&self) -> &[Binder] {
        match self {
            Decl::Axiom { binders, .. }
            | Decl::Definition { binders, .. }
            | Decl::Theorem { binders, .. }
            | Decl::InstanceDecl { binders, .. } => binders,
            Decl::Inductive { params, .. }
            | Decl::Structure { params, .. }
            | Decl::ClassDecl { params, .. }
            | Decl::ClassAbbrev { params, .. } => params,
            _ => &[],
        }
    }
    /// The type written after the colon, without the binders before it.
    pub fn written_type(&self) -> Option<&Located<SurfaceExpr>> {
        match self {
            Decl::Axiom { ty, .. } | Decl::Theorem { ty, .. } | Decl::InstanceDecl { ty, .. } => {
                Some(ty)
            }
            Decl::Definition { ty, .. } => ty.as_ref(),
            _ => None,
        }
    }
    /// The value written after `:=` (the proof of a theorem), without the
    /// binders before the colon.
    pub fn written_value(&self) -> Option<&Located<SurfaceExpr>> {
        match self {
            Decl::Definition { val, .. } => Some(val),
            Decl::Theorem { proof, .. } => Some(proof),
            Decl::InstanceDecl { val, .. } => val.as_ref(),
            _ => None,
        }
    }
    /// The type of an axiom, definition, theorem or instance with its
    /// binders folded in: `theorem t (n : Nat) : P n` has the full type
    /// `∀ (n : Nat), P n`. `None` for a definition written without a type
    /// and for the other declarations.
    pub fn full_type(&self) -> Option<Located<SurfaceExpr>> {
        let ty = self.written_type()?.clone();
        Some(pi_telescope(self.signature_binders(), ty))
    }
    /// The value of a definition, theorem or instance with its binders
    /// folded in: `def f (n : Nat) : Nat := n + 1` has the full value
    /// `fun (n : Nat) => n + 1`. `None` when there is no value (an axiom,
    /// an instance of the `where` form) and for the other declarations.
    pub fn full_value(&self) -> Option<Located<SurfaceExpr>> {
        let val = self.written_value()?.clone();
        Some(lam_telescope(self.signature_binders(), val))
    }
}
