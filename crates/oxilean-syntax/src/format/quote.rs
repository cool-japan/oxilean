//! `String.quote` and `Char.quoteCore` (`Init/Data/Repr.lean`): the text of a string literal,
//! which is `repr` of a `String` and so what `formatStx` prints for an atom.

/// `Char.quoteCore c inString`: the escape of `c` inside a literal: `\n`, `\t`, `\\`, `\"`, `\'`
/// (only outside a string), `\x` with two lowercase hexadecimal digits for the control
/// characters up to U+001F and for U+007F (`smallCharToHex`, `Nat.digitChar`), else `c` itself.
pub fn char_quote_core(c: char, in_string: bool) -> String {
    match c {
        '\n' => "\\n".to_owned(),
        '\t' => "\\t".to_owned(),
        '\\' => "\\\\".to_owned(),
        '"' => "\\\"".to_owned(),
        '\'' if !in_string => "\\'".to_owned(),
        c if u32::from(c) <= 31 || c == '\x7f' => {
            let n = u32::from(c);
            format!("\\x{}{}", hex_digit(n / 16), hex_digit(n % 16))
        }
        c => c.to_string(),
    }
}

/// `hexDigitRepr n` (`Nat.digitChar` of a digit below 16): `0`-`9`, `a`-`f`.
fn hex_digit(n: u32) -> char {
    char::from_digit(n, 16).unwrap_or('*')
}

/// `String.quote s`: `""` for the empty string, otherwise `"` + every character through
/// [`char_quote_core`] with `inString := true` + `"`.
pub fn string_quote(s: &str) -> String {
    if s.is_empty() {
        return "\"\"".to_owned();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        out.push_str(&char_quote_core(c, true));
    }
    out.push('"');
    out
}
