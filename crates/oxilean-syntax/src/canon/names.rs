//! Names in the canonical text: node kinds and identifiers, read into structured [`Name`]s.
//!
//! The gold printer writes two kinds of names (`gold-tools-v2/Main.lean`, `canonGo` and
//! `identText`):
//!
//! * a **node kind** as `toString k`, Lean's `Name.toString` with escaping
//!   (`Init/Data/ToString/Name.lean`), which this crate implements as [`Name`]'s `Display`;
//! * an **identifier** as its raw source text (`rawVal`, guillemets kept) when that text is not
//!   empty, and otherwise as `toString val`.
//!
//! The readers here turn such texts back into names and say when the text does not determine the
//! name Lean had ([`NameDoubt`]) instead of guessing silently.
//!
//! # Kinds
//!
//! [`read_kind`] reads the text with [`Name::from_display`]. The reading is certain exactly when
//! the name read prints back to the same text and no other name prints the same text
//! ([`display_doubt`]): `Name.toString` is injective on names it prints with escaping whose
//! string components contain no `»`. A name printed without escaping (macro scopes, an
//! inaccessible user name, pseudo-syntax) or with a component containing `»` (which has no
//! escaped form and is printed as it is) prints the same text as a name whose component contains
//! a dot; for such a text with more than one component the reading is reported as doubtful.
//!
//! # Identifiers
//!
//! The raw text of an identifier is source text read by Lean's identifier reader
//! (`identFnAux`, `Lean/Parser/Basic.lean`): components separated by `.`, each either an escaped
//! part `«…»` (up to the first `»`) or an identifier part (`isIdFirst`, then `isIdRest`
//! characters); a dot continues the identifier only when an identifier part or an escaped part
//! follows it (`isIdCont`). Every component is a string component; there are no numeric
//! components. The text is read by that reader itself ([`identifier_name`], which runs
//! `identFnAux` of [`crate::token`] on the text with an empty token table), so the component
//! grammar is ported once.
//!
//! A text that this grammar does not read completely is not an identifier the parser read the
//! ordinary way, and its value cannot be derived from it. In the gold dump this happens only
//! inside Mathlib's super- and subscript parsers (`Mathlib/Util/Superscript.lean`,
//! `scriptFnNoAntiquot` and its `alignSyntax`): they parse the mapped text (`n` for `ⁿ`) and then
//! give each identifier the aligned *source* substring as raw text (`ⁿ`) while keeping the value
//! parsed from the mapped text (`n`). Measured: 3 distinct texts (`ⁿ`, `ₙ`, `ᵐ`), 149
//! occurrences in 75 commands. (The `toString` text of a name built by code with `mkIdent` and a
//! component outside the grammar would land here too; none occurs in the gold dump.) For such a
//! text the value is read with [`Name::from_display`] and marked doubtful
//! ([`NameDoubt::NotIdentifierText`]).
//!
//! # The reader seam
//!
//! The tree reader asks a [`NameSource`] for every name. [`LeanNames`] is the one described
//! above. The trait exists so that a test can substitute a deliberately wrong reader (names kept
//! as opaque strings) and show that the gates catch it.

use crate::name::{Name, NameComponent, NameError, ID_END_ESCAPE};
use crate::token::ident::identifier_name;
use std::borrow::Cow;
use std::fmt;

/// Why the text of a name does not determine the name Lean had.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NameDoubt {
    /// The name read does not print back to the text: the text is not in `Name.toString` form.
    NotDisplayForm,
    /// `Name.toString` prints this name without escaping (macro scopes, inaccessible user name,
    /// pseudo-syntax) and it has more than one component: a component containing `.` would
    /// print the same text.
    PrintedWithoutEscaping,
    /// A string component contains `»` and therefore has no escaped form; a component with a
    /// dot next to it would print the same text.
    UnescapableComponent,
    /// The text of an identifier is not a complete identifier of Lean's source grammar
    /// (`identFnAux`), so its value cannot be derived from it. In the gold dump: the identifiers
    /// of Mathlib's super- and subscript parsers, whose raw text is the source (`ⁿ`) and whose
    /// value is the mapped name (`n`); see the [module documentation](self).
    NotIdentifierText,
}

impl fmt::Display for NameDoubt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NameDoubt::NotDisplayForm => "the text is not the Name.toString form of any name",
            NameDoubt::PrintedWithoutEscaping => {
                "the name is printed without escaping and has several components"
            }
            NameDoubt::UnescapableComponent => "a component contains `»` and has no escaped form",
            NameDoubt::NotIdentifierText => {
                "the text is not an identifier of Lean's source grammar"
            }
        })
    }
}

/// A node kind read from its text.
#[derive(Clone, Debug)]
pub struct KindReading {
    /// The name read.
    pub name: Name,
    /// `None` when the text determines the name; otherwise why it does not.
    pub doubt: Option<NameDoubt>,
}

/// An identifier read from the text the gold printer wrote for it.
#[derive(Clone, Debug)]
pub struct IdentReading {
    /// The raw text (`rawVal`).
    pub raw: Box<str>,
    /// The name (`val`).
    pub val: Name,
    /// `None` when the text determines the name; otherwise why it does not.
    pub doubt: Option<NameDoubt>,
}

/// The source of names for the tree reader: how a kind text and an identifier text become names.
pub trait NameSource {
    /// Reads the text of a node kind.
    fn kind(&self, text: &str) -> Result<KindReading, NameError>;
    /// Reads the text of an identifier with non-empty raw text (the empty identifier under
    /// `hygieneInfo` is handled by the tree reader itself).
    fn ident(&self, text: &str) -> Result<IdentReading, NameError>;
}

/// The readers of this module: [`read_kind`] and [`read_ident`].
#[derive(Clone, Copy, Debug, Default)]
pub struct LeanNames;

impl NameSource for LeanNames {
    fn kind(&self, text: &str) -> Result<KindReading, NameError> {
        read_kind(text)
    }

    fn ident(&self, text: &str) -> Result<IdentReading, NameError> {
        read_ident(text)
    }
}

/// Whether the `Display` text of `name` determines it (see the [module documentation](self)).
///
/// `None` when every name printing as `name.to_string()` equals `name`. A name of one component
/// is always determined (only a dot could be misplaced); a longer name is determined when it is
/// printed with escaping and none of its components contains `»`.
pub fn display_doubt(name: &Name) -> Option<NameDoubt> {
    if name.get_num_parts() <= 1 {
        return None;
    }
    if !name.escaping_applies() {
        return Some(NameDoubt::PrintedWithoutEscaping);
    }
    let has_unescapable = name
        .components()
        .iter()
        .any(|c| matches!(c, NameComponent::Str(s) if s.contains(ID_END_ESCAPE)));
    has_unescapable.then_some(NameDoubt::UnescapableComponent)
}

/// Reads the text of a node kind (`Name.toString` form) into a name, with its doubt.
pub fn read_kind(text: &str) -> Result<KindReading, NameError> {
    let name = Name::from_display(text)?;
    let doubt = if name.to_string() != text {
        Some(NameDoubt::NotDisplayForm)
    } else {
        display_doubt(&name)
    };
    Ok(KindReading { name, doubt })
}

/// Reads the text of an identifier with non-empty raw text (see the
/// [module documentation](self)).
pub fn read_ident(text: &str) -> Result<IdentReading, NameError> {
    let (val, doubt) = match identifier_name(text) {
        Some(val) => (val, None),
        None => (
            Name::from_display(text)?,
            Some(NameDoubt::NotIdentifierText),
        ),
    };
    Ok(IdentReading {
        raw: text.into(),
        val,
        doubt,
    })
}

/// `identText` of the gold printer: the raw text of an identifier, or `toString val` when the
/// raw text is empty.
pub fn ident_text<'a>(raw: &'a str, val: &Name) -> Cow<'a, str> {
    if raw.is_empty() {
        Cow::Owned(val.to_string())
    } else {
        Cow::Borrowed(raw)
    }
}
