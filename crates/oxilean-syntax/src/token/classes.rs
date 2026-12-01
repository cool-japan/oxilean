//! Character classes of the token reader that are not identifier classes (those are in
//! [`crate::name`]): Lean's `Char.isWhitespace`, `Char.isDigit`, the hexadecimal digits of
//! `Lean/Parser/Basic.lean` and the default quotable characters.
//!
//! All of Lean's tests here are ASCII-only. In particular `Char.isWhitespace` is **not** Rust's
//! [`char::is_whitespace`]: a form feed, a no-break space or an em space is not whitespace for
//! Lean.

use crate::name::{is_id_begin_escape, is_id_first};

/// `Char.isWhitespace`: space, tab, carriage return or line feed, nothing else.
pub fn is_whitespace(c: char) -> bool {
    c == ' ' || c == '\t' || c == '\r' || c == '\n'
}

/// `Char.isDigit`: `0`-`9`.
pub fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// `Char.isAlpha`: an ASCII letter.
pub fn is_alpha(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// The private `isHexDigit` of `Lean/Parser/Basic.lean`: `0`-`9`, `a`-`f`, `A`-`F`.
pub fn is_hex_digit(c: char) -> bool {
    c.is_ascii_hexdigit()
}

/// `isQuotableCharDefault`: the characters that may follow a backslash on their own in a string
/// or character literal: `\ " ' r n t`.
pub fn is_quotable_char_default(c: char) -> bool {
    c == '\\' || c == '"' || c == '\'' || c == 'r' || c == 'n' || c == 't'
}

/// The private `isIdFirstOrBeginEscape`: may start an identifier (after a backquote: a name
/// literal).
pub fn is_id_first_or_begin_escape(c: char) -> bool {
    is_id_first(c) || is_id_begin_escape(c)
}
