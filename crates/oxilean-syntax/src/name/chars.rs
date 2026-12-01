//! Identifier character classes (`Init/Meta/Defs.lean`, lines 97-142 of Lean v4.37.0-rc1).
//!
//! These decide which name components `Name.toString` prints without `«»`, and they are the
//! classes the token reader uses for identifiers. `Char.isAlpha`, `Char.isDigit` and
//! `Char.isAlphanum` of Lean are ASCII-only, and so are the tests here.

/// `idBeginEscape`: the character that opens an escaped identifier component, `«`.
pub const ID_BEGIN_ESCAPE: char = '«';

/// `idEndEscape`: the character that closes an escaped identifier component, `»`.
pub const ID_END_ESCAPE: char = '»';

/// `isIdBeginEscape`.
pub fn is_id_begin_escape(c: char) -> bool {
    c == ID_BEGIN_ESCAPE
}

/// `isIdEndEscape`.
pub fn is_id_end_escape(c: char) -> bool {
    c == ID_END_ESCAPE
}

/// `isGreek`: `U+0391 ..= U+03DD`.
pub fn is_greek(c: char) -> bool {
    let v = c as u32;
    (0x391..=0x3dd).contains(&v)
}

/// `isLetterLike`: the non-ASCII characters that may appear in an identifier.
///
/// Lower Greek without `λ`, upper Greek without `Π` and `Σ`, Coptic letters, polytonic Greek, the
/// letter-like block, mathematical script/double-struck/Fraktur letters, the Latin-1 letters
/// without `×` and `÷`, and Latin Extended-A.
pub fn is_letter_like(c: char) -> bool {
    let v = c as u32;
    ((0x3b1..=0x3c9).contains(&v) && v != 0x3bb)
        || ((0x391..=0x3a9).contains(&v) && v != 0x3a0 && v != 0x3a3)
        || (0x3ca..=0x3fb).contains(&v)
        || (0x1f00..=0x1ffe).contains(&v)
        || (0x2100..=0x214f).contains(&v)
        || (0x1d49c..=0x1d59f).contains(&v)
        || ((0x00c0..=0x00ff).contains(&v) && v != 0x00d7 && v != 0x00f7)
        || (0x0100..=0x017f).contains(&v)
}

/// `isNumericSubscript`: `₀ ..= ₉`.
pub fn is_numeric_subscript(c: char) -> bool {
    let v = c as u32;
    (0x2080..=0x2089).contains(&v)
}

/// `isSubScriptAlnum`: subscript digits and the subscript letters Lean accepts in identifiers.
pub fn is_sub_script_alnum(c: char) -> bool {
    let v = c as u32;
    is_numeric_subscript(c)
        || (0x2090..=0x209c).contains(&v)
        || (0x1d62..=0x1d6a).contains(&v)
        || v == 0x2c7c
}

/// `isIdFirst`: may start an identifier component: an ASCII letter, `_`, or a letter-like
/// character.
pub fn is_id_first(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || is_letter_like(c)
}

/// `isIdRest`: may continue an identifier component: an ASCII letter or digit, `_`, `'`, `!`,
/// `?`, a letter-like character or a subscript.
pub fn is_id_rest(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || c == '_'
        || c == '\''
        || c == '!'
        || c == '?'
        || is_letter_like(c)
        || is_sub_script_alnum(c)
}
