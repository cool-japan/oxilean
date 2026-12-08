//! The exported view of a module, derived from its checked private
//! constants and the dump's `visibility` record.
//!
//! Lean 4.37 writes a module's exported `.olean` part from its private
//! environment (`src/Lean/AddDecl.lean`, lines 126-141, the
//! `OLeanLevel.exported` branch): a constant the exported part does not have
//! is dropped, and a constant whose value is not exposed becomes an axiom —
//!
//! * a theorem: an axiom with `isUnsafe := false`;
//! * a definition: an axiom with `isUnsafe := safety != .safe`;
//! * an opaque constant: an axiom with `isUnsafe := isUnsafe`.
//!
//! The dump then leaves out every unsafe constant (`RECORDS.md` section 3),
//! after the transformation. Which constants are visible and which values
//! are exposed is data (the `visibility` record, `RECORDS.md` section 5.2),
//! never a rule on names. The dump measured that the exported level makes no
//! other change (0 type or value changes), which is what makes the
//! derivation valid; gate G-2 checks it constant by constant.
//!
//! A theorem that several modules realized has a row (and its own copy) in
//! each; which copy an environment keeps is Lean's import rule, ported in
//! [`crate::resolve`], not here.
//!
//! [`exported_form`] decides what one row's exported part makes of the
//! constant and [`derive()`] applies it to a declaration-record part: the one
//! derivation of the crate. The loader ([`crate::loader`]) serves the parts it
//! returns (materialized), gate G-2 compares them with the dump's exported
//! declarations and the header gate hashes them against real Lean.

use oxilean_kernel::DefinitionSafety;

use crate::cache::module::VisEntry;
use crate::compare::DeclPart;
use crate::error::{LibraryError, LibraryResult};
use crate::tables::common::ConstKind;
use crate::tables::types::ValueVisibility;

/// What the exported level makes of a private constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportedForm {
    /// The constant as it is.
    Same,
    /// An axiom of the constant's name, universe parameters and type.
    Axiom {
        /// The axiom's `isUnsafe`.
        is_unsafe: bool,
    },
    /// Not in the exported view.
    Absent,
}

/// The facts of a private constant [`exported_form`] needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivateShape {
    /// The kind.
    pub kind: ConstKind,
    /// `isUnsafe` of the axiom the constant would become (theorem: `false`;
    /// definition: `safety != .safe`; opaque: `isUnsafe`; else `false`).
    pub unsafe_as_axiom: bool,
    /// Whether the constant itself is unsafe.
    pub is_unsafe: bool,
}

/// Lean's `OLeanLevel.exported` transformation followed by the dump's
/// exclusion of unsafe constants.
///
/// # Errors
/// A hidden value on a constant that has no value (the record contradicts
/// itself).
pub fn exported_form(shape: PrivateShape, vis: Option<&VisEntry>) -> LibraryResult<ExportedForm> {
    let Some(vis) = vis else {
        return Ok(ExportedForm::Absent);
    };
    if !vis.visible {
        return Ok(ExportedForm::Absent);
    }
    let form = match vis.value {
        ValueVisibility::Exposed | ValueVisibility::None => ExportedForm::Same,
        ValueVisibility::Hidden => match shape.kind {
            ConstKind::Thm | ConstKind::Defn | ConstKind::Opaque => ExportedForm::Axiom {
                is_unsafe: shape.unsafe_as_axiom,
            },
            k => {
                return Err(LibraryError::Invalid(format!(
                    "a hidden value on a constant of kind {k:?}"
                )))
            }
        },
    };
    let unsafe_after = match form {
        ExportedForm::Same => shape.is_unsafe,
        ExportedForm::Axiom { is_unsafe } => is_unsafe,
        ExportedForm::Absent => false,
    };
    Ok(if unsafe_after {
        ExportedForm::Absent
    } else {
        form
    })
}

/// The kind of the derived constant.
#[must_use]
pub fn derived_kind(shape: PrivateShape, form: ExportedForm) -> Option<ConstKind> {
    match form {
        ExportedForm::Same => Some(shape.kind),
        ExportedForm::Axiom { .. } => Some(ConstKind::Axiom),
        ExportedForm::Absent => None,
    }
}

/// Two kinds as the same kind (`rec` and `recursor` name one kind).
#[must_use]
pub fn same_kind(a: ConstKind, b: ConstKind) -> bool {
    let norm = |k| {
        if k == ConstKind::Recursor {
            ConstKind::Rec
        } else {
            k
        }
    };
    norm(a) == norm(b)
}

/// The shape of a declaration-record part.
#[must_use]
pub fn part_shape(p: &DeclPart) -> PrivateShape {
    match p {
        DeclPart::Axiom(_, u) => PrivateShape {
            kind: ConstKind::Axiom,
            unsafe_as_axiom: *u,
            is_unsafe: *u,
        },
        DeclPart::Defn(d) => PrivateShape {
            kind: ConstKind::Defn,
            unsafe_as_axiom: d.safety != DefinitionSafety::Safe,
            is_unsafe: d.safety == DefinitionSafety::Unsafe,
        },
        DeclPart::Thm(_) => PrivateShape {
            kind: ConstKind::Thm,
            unsafe_as_axiom: false,
            is_unsafe: false,
        },
        DeclPart::Opaque(d) => PrivateShape {
            kind: ConstKind::Opaque,
            unsafe_as_axiom: d.is_unsafe,
            is_unsafe: d.is_unsafe,
        },
        DeclPart::Quot(..) => PrivateShape {
            kind: ConstKind::Quot,
            unsafe_as_axiom: false,
            is_unsafe: false,
        },
        DeclPart::Induct(d) => PrivateShape {
            kind: ConstKind::Induct,
            unsafe_as_axiom: d.is_unsafe,
            is_unsafe: d.is_unsafe,
        },
        DeclPart::Ctor(d) => PrivateShape {
            kind: ConstKind::Ctor,
            unsafe_as_axiom: d.is_unsafe,
            is_unsafe: d.is_unsafe,
        },
        DeclPart::Rec(d) => PrivateShape {
            kind: ConstKind::Rec,
            unsafe_as_axiom: d.is_unsafe,
            is_unsafe: d.is_unsafe,
        },
    }
}

/// The derivation: the part a form makes of a declaration-record part
/// (`None`: absent). [`ExportedForm::Axiom`] keeps the name, the universe
/// parameters and the type (Lean's `AddDecl`, the `OLeanLevel.exported`
/// branch).
#[must_use]
pub fn derive(p: &DeclPart, form: ExportedForm) -> Option<DeclPart> {
    match form {
        ExportedForm::Same => Some(p.clone()),
        ExportedForm::Axiom { is_unsafe } => Some(DeclPart::Axiom(p.common().clone(), is_unsafe)),
        ExportedForm::Absent => None,
    }
}

/// The exported part one module's row makes of a private part: [`derive()`]
/// with [`exported_form`] of the row's visibility.
///
/// # Errors
/// As [`exported_form`].
pub fn derive_row(p: &DeclPart, vis: Option<&VisEntry>) -> LibraryResult<Option<DeclPart>> {
    Ok(derive(p, exported_form(part_shape(p), vis)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vis(visible: bool, value: ValueVisibility) -> VisEntry {
        VisEntry {
            visible,
            value,
            exported_kind: None,
        }
    }

    fn thm() -> PrivateShape {
        PrivateShape {
            kind: ConstKind::Thm,
            unsafe_as_axiom: false,
            is_unsafe: false,
        }
    }

    #[test]
    fn a_hidden_theorem_is_an_axiom() {
        let h = vis(true, ValueVisibility::Hidden);
        let f = exported_form(thm(), Some(&h)).expect("form");
        assert_eq!(f, ExportedForm::Axiom { is_unsafe: false });
    }

    #[test]
    fn a_hidden_partial_definition_is_left_out() {
        let shape = PrivateShape {
            kind: ConstKind::Defn,
            unsafe_as_axiom: true,
            is_unsafe: false,
        };
        let h = vis(true, ValueVisibility::Hidden);
        assert_eq!(
            exported_form(shape, Some(&h)).expect("form"),
            ExportedForm::Absent
        );
    }

    #[test]
    fn an_invisible_or_missing_row_is_absent() {
        let n = vis(false, ValueVisibility::None);
        assert_eq!(
            exported_form(thm(), Some(&n)).expect("form"),
            ExportedForm::Absent
        );
        assert_eq!(
            exported_form(thm(), None).expect("form"),
            ExportedForm::Absent
        );
    }

    /// `AddDecl` at the exported level: a definition or theorem whose value
    /// is hidden keeps its name, universe parameters and type as an axiom.
    #[test]
    fn derive_makes_a_hidden_definition_an_axiom() {
        use oxilean_export::records::{ConstRec, DefnRec};
        let common = ConstRec {
            name: 1,
            level_params: vec![2].into_boxed_slice(),
            ty: 3,
        };
        let defn = DeclPart::Defn(DefnRec {
            common: common.clone(),
            value: 4,
            hints: oxilean_kernel::ReducibilityHint::Regular(1),
            safety: DefinitionSafety::Safe,
            all: vec![1].into_boxed_slice(),
        });
        let shape = part_shape(&defn);
        let h = vis(true, ValueVisibility::Hidden);
        let form = exported_form(shape, Some(&h)).expect("form");
        assert_eq!(derive(&defn, form), Some(DeclPart::Axiom(common, false)));
        let e = vis(true, ValueVisibility::Exposed);
        let form = exported_form(shape, Some(&e)).expect("form");
        assert_eq!(derive(&defn, form), Some(defn.clone()));
        let n = vis(false, ValueVisibility::None);
        assert_eq!(derive_row(&defn, Some(&n)).expect("derive"), None);
    }

    #[test]
    fn a_hidden_value_on_an_inductive_is_an_error() {
        let shape = PrivateShape {
            kind: ConstKind::Induct,
            unsafe_as_axiom: false,
            is_unsafe: false,
        };
        let h = vis(true, ValueVisibility::Hidden);
        assert!(exported_form(shape, Some(&h)).is_err());
    }
}
