//! AST pieces of the declarations that keep a body: `structure`, `class`
//! (with `class inductive` and `class abbrev`), `inductive` and `alias`.
//!
//! The declarations themselves are variants of [`Decl`](super::Decl); this
//! module holds the parts they are made of:
//!
//! - [`StructParent`]: one entry of an `extends` clause, a term with an
//!   optional projection name (`toQ : Q a b`);
//! - [`StructCtor`]: the explicit constructor name of a structure
//!   (`where private mk ::`);
//! - [`DeclModifier`]: `private` / `protected` on a constructor or a field;
//! - [`AliasNames`]: the new names of an `alias`, single or iff form.
//!
//! [`FieldDecl`](super::FieldDecl) and [`Constructor`](super::Constructor)
//! stay in `types.rs` next to the other declaration parts; their helper
//! methods (`full_type`, ...) are here.

use super::types::{Binder, BinderKind, Constructor, FieldDecl, Located, SurfaceExpr};
use crate::tokens::Span;

/// Visibility modifier written before a structure constructor, a field or an
/// inductive constructor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclModifier {
    /// `private`
    Private,
    /// `protected`
    Protected,
}

impl DeclModifier {
    /// The modifier for a keyword, if `word` is one.
    pub fn from_keyword(word: &str) -> Option<Self> {
        match word {
            "private" => Some(DeclModifier::Private),
            "protected" => Some(DeclModifier::Protected),
            _ => None,
        }
    }
    /// The keyword as written in the source.
    pub fn keyword(&self) -> &'static str {
        match self {
            DeclModifier::Private => "private",
            DeclModifier::Protected => "protected",
        }
    }
}

/// One parent of a structure or class: `extends P a` or
/// `extends toQ : Q a b`.
#[derive(Clone, Debug, PartialEq)]
pub struct StructParent {
    /// Name of the projection to the parent, when the source gives one
    /// (`toQ` in `toQ : Q a b`).
    pub proj_name: Option<String>,
    /// The parent as a term (`Module.Finite R A`, `G ≃ H`, ...).
    pub ty: Located<SurfaceExpr>,
}

/// The explicit constructor of a structure or class:
/// `where [modifier] name binders ::`.
#[derive(Clone, Debug, PartialEq)]
pub struct StructCtor {
    /// Constructor name.
    pub name: String,
    /// `private` / `protected`, if written.
    pub modifier: Option<DeclModifier>,
    /// Binder updates of the structure's parameters in the constructor's
    /// type (`toLp (p) ::` makes `p` explicit); empty when none are written.
    pub binders: Vec<Binder>,
}

/// The new names introduced by an `alias` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AliasNames {
    /// `alias new := old`
    Single(String),
    /// `alias ⟨mp, mpr⟩ := old` for an iff theorem `old`; a name written as
    /// `_` is `None` (that direction gets no alias).
    Iff {
        /// Name of the forward direction (`old.mp`).
        mp: Option<String>,
        /// Name of the backward direction (`old.mpr`).
        mpr: Option<String>,
    },
}

impl AliasNames {
    /// The names this alias introduces, in source order.
    pub fn introduced(&self) -> Vec<&str> {
        match self {
            AliasNames::Single(name) => vec![name.as_str()],
            AliasNames::Iff { mp, mpr } => [mp, mpr]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect(),
        }
    }
}

impl StructParent {
    /// A parent written without a projection name.
    pub fn new(ty: Located<SurfaceExpr>) -> Self {
        StructParent {
            proj_name: None,
            ty,
        }
    }
    /// Head constant of the parent term after stripping application
    /// arguments (`Module.Finite R A` gives `Module.Finite`), or `None`
    /// when the head is not a name (`G ≃ H` written with an operator the
    /// parser keeps as application gives its first atom).
    pub fn head_name(&self) -> Option<String> {
        head_constant(&self.ty.value)
    }
}

/// Head constant of a term: strip leading Pi binders and application
/// arguments, then render a `Var` / `Proj` chain as a dotted name.
pub fn head_constant(expr: &SurfaceExpr) -> Option<String> {
    match expr {
        SurfaceExpr::Pi(_, body) => head_constant(&body.value),
        SurfaceExpr::App(fun, _) => head_constant(&fun.value),
        SurfaceExpr::Var(name) => Some(name.clone()),
        SurfaceExpr::Proj(base, field) => {
            head_constant(&base.value).map(|prefix| format!("{}.{}", prefix, field))
        }
        _ => None,
    }
}

/// `binders → body` as one Pi term (just `body` without binders).
fn pi_over(binders: &[Binder], body: Located<SurfaceExpr>) -> Located<SurfaceExpr> {
    if binders.is_empty() {
        return body;
    }
    let span = body.span.clone();
    Located::new(SurfaceExpr::Pi(binders.to_vec(), Box::new(body)), span)
}

impl FieldDecl {
    /// An explicit field `name : ty [:= default]` without binders or
    /// modifier, as written one per line in a `where` block.
    pub fn simple(
        name: impl Into<String>,
        ty: Located<SurfaceExpr>,
        default: Option<Located<SurfaceExpr>>,
    ) -> Self {
        FieldDecl {
            names: vec![name.into()],
            modifier: None,
            binder_kind: BinderKind::Default,
            binders: Vec::new(),
            ty: Some(ty),
            default,
        }
    }
    /// The type of each field of the group: the binders written after the
    /// names folded into the type (`f (x : A) : B` has type `∀ (x : A), B`).
    /// `None` for a default-value override, which has no type.
    pub fn full_type(&self) -> Option<Located<SurfaceExpr>> {
        self.ty.clone().map(|ty| pi_over(&self.binders, ty))
    }
}

impl Constructor {
    /// A constructor written `| name : ty`.
    pub fn typed(name: impl Into<String>, ty: Located<SurfaceExpr>) -> Self {
        Constructor {
            name: name.into(),
            modifier: None,
            binders: Vec::new(),
            ty: Some(ty),
        }
    }
    /// The constructor's type: its binders folded over its written type,
    /// or, when no type is written, over the inductive type `ind_name`
    /// applied to its parameters `params` (what Lean takes for `| c (x : A)`).
    pub fn full_type(
        &self,
        ind_name: &str,
        params: &[Binder],
        span: &Span,
    ) -> Located<SurfaceExpr> {
        let result = match &self.ty {
            Some(ty) => ty.clone(),
            None => {
                let mut applied =
                    Located::new(SurfaceExpr::Var(ind_name.to_string()), span.clone());
                for param in params {
                    let arg = if param.name == "_" {
                        SurfaceExpr::Hole
                    } else {
                        SurfaceExpr::Var(param.name.clone())
                    };
                    applied = Located::new(
                        SurfaceExpr::App(
                            Box::new(applied),
                            Box::new(Located::new(arg, span.clone())),
                        ),
                        span.clone(),
                    );
                }
                applied
            }
        };
        pi_over(&self.binders, result)
    }
}
