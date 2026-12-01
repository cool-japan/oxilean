//! Text forms of names: `Name.toString`, `String.toName`, the display reader, and serde.
//!
//! Sources: `Init/Data/ToString/Name.lean` (`escapePart`, `toStringWithSep`, `toStringWithToken`,
//! `toString`) and `Init/Meta/Defs.lean` (`splitNameLit`, `Substring.Raw.toName`). The behaviour
//! is checked against real Lean in `tests/name_lean.rs` (fixture `tests/fixtures/name_fixture.*`).

use super::chars::{
    is_id_begin_escape, is_id_end_escape, is_id_first, is_id_rest, ID_BEGIN_ESCAPE, ID_END_ESCAPE,
};
use super::{Name, NameComponent, NameError, NameView};
use serde::de::{self, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// `needsNoEscape`: the component is a plain identifier component.
///
/// Lean first runs a byte-wise ASCII test and then the general one; a string that passes the
/// ASCII test passes the general one, so only the general test is needed here.
fn needs_no_escape(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => is_id_first(first) && chars.all(is_id_rest),
        None => false,
    }
}

/// `Name.escapePart`: a name component in a form that reads back, if there is one.
///
/// * a plain identifier component is returned unchanged (unless `force`);
/// * any other component is wrapped in `«»`, **unless it contains `»`**: then there is no
///   escaped form and the result is `None` (`Name.toString` prints such a component as it is);
/// * the empty component is `«»`.
pub fn escape_part(s: &str, force: bool) -> Option<String> {
    if s.is_empty() {
        return Some(format!("{ID_BEGIN_ESCAPE}{ID_END_ESCAPE}"));
    }
    if !force && needs_no_escape(s) {
        Some(s.to_owned())
    } else if s.chars().any(is_id_end_escape) {
        None
    } else {
        Some(format!("{ID_BEGIN_ESCAPE}{s}{ID_END_ESCAPE}"))
    }
}

/// `maybeEscape` of `toStringWithSep`.
fn push_maybe_escape(out: &mut String, s: &str, escape: bool, force: bool) {
    if escape {
        match escape_part(s, force) {
            Some(escaped) => out.push_str(&escaped),
            None => out.push_str(s),
        }
    } else {
        out.push_str(s);
    }
}

/// `Name.splitNameLit`: cuts the text of a name (without a leading backtick) into its
/// dot-separated components, each still in source form (`foo.bla.«bo.o»` gives `foo`, `bla`,
/// `«bo.o»`). Returns the empty list when the text is not a name.
///
/// A component is an escaped part `«…»` (up to the first `»`), an identifier part (`isIdFirst`
/// followed by `isIdRest` characters) or a run of ASCII digits; components are separated by
/// single dots and nothing may precede, follow or lie between them.
pub fn split_name_lit(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    loop {
        let Some(first) = rest.chars().next() else {
            // An empty text, or nothing after a dot: not a name.
            return Vec::new();
        };
        let len = if is_id_begin_escape(first) {
            // `takeWhile (!isIdEndEscape ·)` and one more character, which must be `»`.
            match rest.find(ID_END_ESCAPE) {
                Some(end) => end + ID_END_ESCAPE.len_utf8(),
                None => return Vec::new(),
            }
        } else if is_id_first(first) {
            rest.find(|c: char| !is_id_rest(c)).unwrap_or(rest.len())
        } else if first.is_ascii_digit() {
            rest.find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len())
        } else {
            return Vec::new();
        };
        parts.push(&rest[..len]);
        rest = &rest[len..];
        // `splitRest`: a dot continues, the end finishes, anything else is not a name.
        if rest.is_empty() {
            return parts;
        }
        match rest.strip_prefix('.') {
            Some(after_dot) => rest = after_dot,
            None => return Vec::new(),
        }
    }
}

fn parse_numeral(text: &str) -> Result<u64, NameError> {
    let mut value: u64 = 0;
    for b in text.bytes() {
        let digit = u64::from(b - b'0');
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(digit))
            .ok_or_else(|| NameError::NumeralTooLarge(text.to_owned()))?;
    }
    Ok(value)
}

impl Name {
    /// `Name.toString n escape` (`Init/Data/ToString/Name.lean`).
    ///
    /// Components are joined with `.`; numeric components are printed in decimal; the anonymous
    /// name is `[anonymous]`. With `escape`, string components that are not plain identifier
    /// components are wrapped in `«»` ([`escape_part`]), **except** that nothing is escaped when
    /// the name
    ///
    /// * is an inaccessible user name ([`Name::is_inaccessible_user_name`]),
    /// * has macro scopes ([`Name::has_macro_scopes`]), or
    /// * may be pseudo-syntax of the delaborator: it is the name `_`, or its first component is a
    ///   string starting with `#` or `?`.
    ///
    /// The result does not always read back (Lean documents the same): see
    /// [`Name::from_display`].
    pub fn to_string_with(&self, escape: bool) -> String {
        self.to_string_with_token(escape, &|_| false)
    }

    /// `Name.toStringWithToken n escape isToken`: like [`Name::to_string_with`], and additionally
    /// escapes the last string component when the text printed so far would otherwise be a token
    /// (`is_token` is asked about the whole text up to and including that component).
    pub fn to_string_with_token(&self, escape: bool, is_token: &dyn Fn(&str) -> bool) -> String {
        let escape = escape && self.escaping_applies();
        let mut out = String::new();
        self.write_with_sep(".", escape, Some(is_token), &mut out);
        out
    }

    /// Whether `Name.toString` escapes the components of this name: the condition at the start
    /// of `Name.toStringWithToken` (not an inaccessible user name, no macro scopes, not
    /// pseudo-syntax ([`Name::maybe_pseudo_syntax`])).
    pub fn escaping_applies(&self) -> bool {
        !self.is_inaccessible_user_name() && !self.has_macro_scopes() && !self.maybe_pseudo_syntax()
    }

    /// `maybePseudoSyntax` of `Name.toStringWithToken`: the name `_`, or a first component that
    /// is a string starting with `#` or `?` (pseudo-syntax of the delaborator).
    pub fn maybe_pseudo_syntax(&self) -> bool {
        if self.eq_str("_") {
            return true;
        }
        match self.get_root().view() {
            NameView::Str(_, s) => s.starts_with('#') || s.starts_with('?'),
            _ => false,
        }
    }

    /// `Name.toStringWithSep sep escape n isToken`. `out` must be empty on entry: `is_token` is
    /// asked about its whole content.
    fn write_with_sep(
        &self,
        sep: &str,
        escape: bool,
        is_token: Option<&dyn Fn(&str) -> bool>,
        out: &mut String,
    ) {
        match self.view() {
            NameView::Anonymous => out.push_str("[anonymous]"),
            NameView::Str(p, s) if p.is_anonymous() => {
                let force = is_token.is_some_and(|f| f(s));
                push_maybe_escape(out, s, escape, force);
            }
            NameView::Num(p, v) if p.is_anonymous() => out.push_str(&v.to_string()),
            NameView::Str(p, s) => {
                p.write_with_sep(sep, escape, is_token, out);
                out.push_str(sep);
                let mark = out.len();
                push_maybe_escape(out, s, escape, false);
                if escape && is_token.is_some_and(|f| f(out)) {
                    out.truncate(mark);
                    push_maybe_escape(out, s, escape, true);
                }
            }
            NameView::Num(p, v) => {
                p.write_with_sep(sep, escape, None, out);
                out.push_str(sep);
                out.push_str(&v.to_string());
            }
        }
    }

    /// `String.toName` (`Substring.Raw.toName`, `Init/Meta/Defs.lean`): Lean's own reader of
    /// names, the one behind name literals.
    ///
    /// The text is cut by [`split_name_lit`]; an escaped component `«…»` becomes the string
    /// between the brackets, a run of digits a numeric component (decimal, leading zeros
    /// allowed), anything else a string component. **A text that is not a name gives the
    /// anonymous name** (so do `""` and `"[anonymous]"`), as in Lean.
    ///
    /// The only error is a numeral that does not fit into 64 bits.
    pub fn from_lean_string(text: &str) -> Result<Name, NameError> {
        let mut name = Name::anonymous();
        for part in split_name_lit(text) {
            let mut chars = part.chars();
            name = match chars.next() {
                Some(first) if is_id_begin_escape(first) => {
                    let inner = &part[first.len_utf8()..part.len() - ID_END_ESCAPE.len_utf8()];
                    Name::mk_str(&name, inner)
                }
                Some(first) if first.is_ascii_digit() => Name::mk_num(&name, parse_numeral(part)?),
                _ => Name::mk_str(&name, part),
            };
        }
        Ok(name)
    }

    /// The reader for texts produced by `Display` (Lean's `Name.toString`): the inverse this crate
    /// uses for node kinds and names in canonical trees and dump records.
    ///
    /// Rules, applied to the whole text:
    ///
    /// 1. `[anonymous]` is the anonymous name.
    /// 2. Otherwise the text is a sequence of components separated by `.`. At the start of a
    ///    component, `«` opens an escaped component that runs to the next `»`, provided that `»`
    ///    is followed by `.` or by the end of the text; its content, which may contain dots, is a
    ///    string component.
    /// 3. Any other component runs to the next `.` (or the end). If it is a non-empty run of
    ///    ASCII digits it is a numeric component; otherwise it is a string component, taken
    ///    verbatim (this covers what `Name.toString` prints unescaped: components of
    ///    inaccessible, macro-scoped and pseudo-syntax names, and components containing `»`).
    ///
    /// The reader is total except for numerals that do not fit into 64 bits.
    ///
    /// # When the round trip holds
    ///
    /// `Name::from_display(&n.to_string()) == Ok(n)` holds when `Name.toString` printed `n` with
    /// escaping (it has no macro scopes, is not an inaccessible user name, is not pseudo-syntax)
    /// and no string component of `n` contains `»`. It also holds without escaping as long as
    /// every string component is non-empty, contains no `.`, is not a run of digits and does not
    /// have the form `«…»`. Outside these cases `Name.toString` is not injective (Lean says so in
    /// its documentation) and the reader returns the reading described by the rules above. The
    /// serde form of names ([`Name`]'s `Serialize`) switches to a list of components exactly when
    /// the round trip fails, so stored names are never ambiguous.
    pub fn from_display(text: &str) -> Result<Name, NameError> {
        if text == "[anonymous]" {
            return Ok(Name::anonymous());
        }
        let mut name = Name::anonymous();
        let mut rest = text;
        loop {
            let mut escaped: Option<(&str, &str)> = None;
            if let Some(body) = rest.strip_prefix(ID_BEGIN_ESCAPE) {
                if let Some(end) = body.find(ID_END_ESCAPE) {
                    let after = &body[end + ID_END_ESCAPE.len_utf8()..];
                    if after.is_empty() || after.starts_with('.') {
                        escaped = Some((&body[..end], after));
                    }
                }
            }
            match escaped {
                Some((inner, after)) => {
                    name = Name::mk_str(&name, inner);
                    rest = after;
                }
                None => {
                    let end = rest.find('.').unwrap_or(rest.len());
                    let part = &rest[..end];
                    name = if !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) {
                        Name::mk_num(&name, parse_numeral(part)?)
                    } else {
                        Name::mk_str(&name, part)
                    };
                    rest = &rest[end..];
                }
            }
            match rest.strip_prefix('.') {
                Some(after_dot) => rest = after_dot,
                None => return Ok(name),
            }
        }
    }

    /// `true` when the `Display` text of the name reads back to the same name with
    /// [`Name::from_display`].
    pub fn display_round_trips(&self) -> bool {
        matches!(Name::from_display(&self.to_string()), Ok(back) if back == *self)
    }
}

/// Serialized as a JSON **string** in `Display` form (`"Lean.Parser.Term.app"`,
/// `"«term_+_»"`, `"[anonymous]"`) when that text reads back to the same name
/// ([`Name::display_round_trips`]), and otherwise as a JSON **array** of the components from the
/// root, strings for string components and numbers for numeric ones
/// (`["a.b»", "c"]`, `["_private", "M", 0, "f"]`). Format-version-1 dump files contain only the
/// string form.
impl Serialize for Name {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let text = self.to_string();
        if matches!(Name::from_display(&text), Ok(back) if back == *self) {
            return serializer.serialize_str(&text);
        }
        let components = self.components();
        let mut seq = serializer.serialize_seq(Some(components.len()))?;
        for component in components {
            match component {
                NameComponent::Str(s) => seq.serialize_element(s)?,
                NameComponent::Num(i) => seq.serialize_element(&i)?,
            }
        }
        seq.end()
    }
}

/// One element of the array form of a serialized name.
#[derive(Deserialize)]
#[serde(untagged)]
enum OwnedComponent {
    Num(u64),
    Str(String),
}

struct NameVisitor;

impl<'de> Visitor<'de> for NameVisitor {
    type Value = Name;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a name: a string in Name.toString form or an array of components")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Name, E> {
        Name::from_display(text).map_err(E::custom)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Name, A::Error> {
        let mut name = Name::anonymous();
        while let Some(component) = seq.next_element::<OwnedComponent>()? {
            name = match component {
                OwnedComponent::Num(i) => Name::mk_num(&name, i),
                OwnedComponent::Str(s) => Name::mk_str(&name, &s),
            };
        }
        Ok(name)
    }
}

/// Accepts both forms described at the `Serialize` implementation.
impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Name, D::Error> {
        deserializer.deserialize_any(NameVisitor)
    }
}
