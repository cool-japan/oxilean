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

/// `String.trimAscii` (`Init/Data/String/TakeDrop.lean`): the string without leading and
/// trailing [`is_whitespace`] characters (**not** form feed, unlike Rust's `str::trim_ascii`).
/// The one port of it in the crate (the W9 gatekeeper's fix GK-12): the token functions, the
/// information of the combinators, the grammar compiler and the command side all use it.
pub fn trim_ascii(s: &str) -> &str {
    s.trim_matches(is_whitespace)
}

/// `String.trimAsciiEnd` (`Init/Data/String/Slice/Pattern.lean`, line 715): drops
/// [`is_whitespace`] characters at the end.
pub fn trim_ascii_end(s: &str) -> &str {
    s.trim_end_matches(is_whitespace)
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
