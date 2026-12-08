//! The field verdict: what `e.f` is when the type of `e` has no field `f` in OxiLean's
//! environment (section 2.5 of the design).
//!
//! - The type is unknown, a metavariable, or its head is no constant: OxiLean cannot check it.
//! - The head is a declaration of this file OxiLean did not elaborate: the file gap.
//! - Lean's library has `C.f` (or it is a generated name of a constant Lean has): a constant of
//!   Lean's library.
//! - The head is on [`FIELD_COMPLETE_TYPES`]: Lean's own error, "Invalid field", certified.
//! - Otherwise OxiLean cannot check it.

use super::{certify_no_such_field, Limit, LimitKind, UserError};
use crate::elaborate::missing_core::{file_gap_entry, lean_library_has};
use crate::elaborate::ElabError;

/// The types of Lean's `Init` without parent structures whose whole namespace OxiLean knows:
/// every constant `C.f` Lean has is in `data/lean_init_names.txt` or is a generated name
/// ([`super::names::is_generated_suffix`]). For these Lean's field notation finds `C.f` or
/// nothing (`Not` is no type: it is unfolded first).
pub const FIELD_COMPLETE_TYPES: &[&str] =
    &["And", "Or", "Iff", "Exists", "Eq", "Nat", "List", "Prod"];

/// Whether `head` is on [`FIELD_COMPLETE_TYPES`].
pub fn is_field_complete(head: &str) -> bool {
    FIELD_COMPLETE_TYPES.contains(&head)
}

/// The error for the field `field` of a term whose type has the head `head` (empty when the
/// type is unknown or its head is no constant); `lean_message` is Lean's "Invalid field" text.
pub fn unknown_field(head: &str, field: &str, lean_message: impl FnOnce() -> String) -> ElabError {
    if head.is_empty() {
        return ElabError::Limit(Limit::new(
            LimitKind::CouldNotCheck,
            format!(
                "OxiLean could not determine the type whose field `{field}` is meant, so it \
                 cannot tell whether Lean finds it"
            ),
        ));
    }
    if let Some((gap, line)) = file_gap_entry(head) {
        return ElabError::Limit(Limit::new(
            LimitKind::FileGap,
            format!("uses `{gap}` (line {line}), which OxiLean did not elaborate"),
        ));
    }
    let qualified = format!("{head}.{field}");
    let generated = super::names::is_generated_suffix(field) && lean_library_has(head);
    if lean_library_has(&qualified) || generated {
        return ElabError::Limit(Limit::new(
            LimitKind::LibraryConstant,
            format!(
                "`{qualified}` is a constant of Lean's library, which OxiLean does not load (it \
                 has its own prelude only): OxiLean does not elaborate what uses it yet"
            ),
        ));
    }
    match certify_no_such_field(head, field) {
        Ok(cert) => ElabError::User(UserError {
            cert,
            message: lean_message(),
            subject: Some(field.to_string()),
        }),
        Err(limit) => ElabError::Limit(limit),
    }
}
