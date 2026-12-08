//! Lean's printing of a name (`Lean.Name.toString`, `Init/Data/ToString/Name.lean`, with
//! `escapePart` of `Init/Meta/Defs.lean`): the one name printer of every surface that shows a
//! declaration name (S2-08 of round 3).
//!
//! A name is printed component by component, joined with `.`; a component that is not a valid
//! identifier (`my weird name`) is written `«my weird name»`, one that contains `»` as it is.
//! `Name.toString` passes no token table, so a keyword component (`def`) is not escaped. Lean
//! never escapes an inaccessible name (`x✝`, a component ending in `_inaccessible`), a name with
//! macro scopes, the hole `_`, or a name whose root starts with `#` or `?` (pseudo-syntax of the
//! delaborator).
//!
//! The input is a declaration name as OxiLean's parser joins it: components joined with `.`, a
//! component that contains a dot kept inside `«…»` (`parser_impl::types::signatures`).

/// Lean's `isLetterLike`.
fn is_letter_like(c: char) -> bool {
    let v = c as u32;
    (0x3b1..=0x3c9).contains(&v) && v != 0x3bb
        || (0x391..=0x3a9).contains(&v) && v != 0x3a0 && v != 0x3a3
        || (0x3ca..=0x3fb).contains(&v)
        || (0x1f00..=0x1ffe).contains(&v)
        || (0x2100..=0x214f).contains(&v)
        || (0x1d49c..=0x1d59f).contains(&v)
        || (0x00c0..=0x00ff).contains(&v) && v != 0x00d7 && v != 0x00f7
        || (0x0100..=0x017f).contains(&v)
}

/// Lean's `isNumericSubscript` and `isSubScriptAlnum`.
fn is_subscript_alnum(c: char) -> bool {
    let v = c as u32;
    (0x2080..=0x2089).contains(&v)
        || (0x2090..=0x209c).contains(&v)
        || (0x1d62..=0x1d6a).contains(&v)
        || v == 0x2c7c
}

/// Lean's `Char.isAlpha` (ASCII letters only) and `Char.isAlphanum`.
fn is_alpha(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// Lean's `isIdFirst`.
pub fn is_id_first(c: char) -> bool {
    is_alpha(c) || c == '_' || is_letter_like(c)
}

/// Lean's `isIdRest`.
pub fn is_id_rest(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '_' | '\'' | '!' | '?')
        || is_letter_like(c)
        || is_subscript_alnum(c)
}

/// Lean's `escapePart s` (without `force`): the component as written in source.
pub fn escape_part(s: &str) -> String {
    let mut chars = s.chars();
    let no_escape = chars.next().is_some_and(is_id_first) && chars.all(is_id_rest);
    if no_escape {
        s.to_string()
    } else if s.contains('\u{BB}') {
        // Lean's `escapePart` gives `none`, and `toString` prints the component as it is.
        s.to_string()
    } else {
        format!("\u{AB}{s}\u{BB}")
    }
}

/// The components of a name joined by OxiLean's parser: split at the dots outside `«…»`, the
/// quotes of a component removed.
pub fn components(joined: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut cur = String::new();
    for c in joined.chars() {
        match c {
            '\u{AB}' if !quoted => quoted = true,
            '\u{BB}' if quoted => quoted = false,
            '.' if !quoted => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts
}

/// Whether Lean prints the name without any escape (`toStringWithToken`: inaccessible names,
/// names with macro scopes, `_`, pseudo-syntax).
fn never_escaped(parts: &[String]) -> bool {
    let inaccessible = parts
        .iter()
        .any(|p| p.contains('\u{271d}') || p.ends_with("_inaccessible"));
    let macro_scopes = parts.iter().any(|p| p == "_hyg");
    let pseudo = parts.len() == 1 && parts[0] == "_"
        || parts
            .first()
            .is_some_and(|r| r.starts_with('#') || r.starts_with('?'));
    inaccessible || macro_scopes || pseudo
}

/// Lean's `Name.toString` of a declaration name joined by OxiLean's parser.
pub fn to_lean_string(joined: &str) -> String {
    let parts = components(joined);
    if never_escaped(&parts) {
        return parts.join(".");
    }
    parts
        .iter()
        .map(|p| escape_part(p))
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_that_are_identifiers_print_as_they_are() {
        for name in [
            "foo",
            "Foo.bar",
            "x'",
            "h₁",
            "α.β",
            "Nat.succ_le",
            "a?",
            "b!",
        ] {
            assert_eq!(to_lean_string(name), name);
        }
    }

    #[test]
    fn other_components_get_guillemets() {
        assert_eq!(to_lean_string("my weird name"), "«my weird name»");
        assert_eq!(to_lean_string("Foo.my weird"), "Foo.«my weird»");
        assert_eq!(to_lean_string("\u{AB}a.b\u{BB}.c"), "«a.b».c");
        assert_eq!(to_lean_string("1x"), "«1x»");
        assert_eq!(to_lean_string("x-y"), "«x-y»");
    }

    #[test]
    fn keywords_and_inaccessible_names_are_not_escaped() {
        // `Name.toString` has no token table: a keyword is a valid identifier part.
        assert_eq!(to_lean_string("Foo.def"), "Foo.def");
        assert_eq!(to_lean_string("x\u{271d}"), "x\u{271d}");
        assert_eq!(to_lean_string("_"), "_");
    }
}
