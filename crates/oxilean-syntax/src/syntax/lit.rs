//! **Lean's literal decoders**, ported once for the whole crate (W9 instrument 2, K3): the values
//! of `num`, `fieldIdx`, `scientific`, `str` and `char` literal nodes (`Init/Meta/Defs.lean` of
//! Lean v4.37.0-rc1, lines 940-1196: `decodeNatLitVal?`, `isNatLit?`, `isFieldIdx?`,
//! `decodeScientificLitVal?`, `isScientificLit?`, `toNat`, `decodeQuotedChar`,
//! `decodeStringGap`, `decodeStrLitAux`, `decodeRawStrLitAux`, `decodeStrLit`, `isStrLit?`,
//! `decodeCharLit`, `isCharLit?`).
//!
//! The decoders walk the text with byte positions (`String.Pos.Raw`) through the runtime's
//! `String.Internal` functions (`Init/Data/String/Bootstrap.lean`), whose answers off a
//! character boundary or past the end are those of the reference model: [`get`] gives the
//! default character `'A'`, [`next`] advances one byte from such a position, and [`extract`] is
//! empty from a start that is not a boundary and runs to the end of the text when the stop is
//! not one. They are therefore total on any text, including the ill-formed literals the parser
//! never builds, and give Lean's answers there too (`tests/fixtures/str_lit_decode.lean`).
//!
//! Lean's naturals are unbounded: [`Nat`] is an arbitrary-precision natural number, so a numeral
//! beyond 64 bits decodes to its value as in Lean (`set_option maxRecDepth
//! 18446744073709551616 in …` stores that number).
//!
//! What the parser accepts is a different question (`quotedCharCoreFn`,
//! `Lean/Parser/Basic.lean`, in [`crate::token`]): it allows a string gap only after a line
//! break, while [`decode_string_gap`] accepts any whitespace after the backslash (the fixture's
//! cases `d13` and `p05`).

use super::{kinds, Syntax, SyntaxNodeKind};
use crate::token::classes::is_whitespace;
use std::cmp::Ordering;
use std::fmt;

// ------------------------------------------------------------------------------------ naturals

/// A natural number of any size (Lean's `Nat`): base-2³² digits, least significant first, no
/// trailing zero digits (zero has none).
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Nat {
    digits: Vec<u32>,
}

impl Nat {
    /// Zero.
    pub fn zero() -> Nat {
        Nat { digits: Vec::new() }
    }

    fn normalized(mut digits: Vec<u32>) -> Nat {
        while digits.last() == Some(&0) {
            digits.pop();
        }
        Nat { digits }
    }

    /// Whether the number is zero.
    pub fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    /// `self * m + a` for small `m` and `a` (the step of every positional decoder).
    pub fn mul_add(&self, m: u32, a: u32) -> Nat {
        let mut out = Vec::with_capacity(self.digits.len() + 1);
        let mut carry = u64::from(a);
        for &d in &self.digits {
            let v = u64::from(d) * u64::from(m) + carry;
            out.push((v & 0xffff_ffff) as u32);
            carry = v >> 32;
        }
        if carry > 0 {
            out.push(carry as u32);
        }
        Nat::normalized(out)
    }

    /// `self + other`.
    pub fn add(&self, other: &Nat) -> Nat {
        let n = self.digits.len().max(other.digits.len());
        let mut out = Vec::with_capacity(n + 1);
        let mut carry = 0u64;
        for i in 0..n {
            let a = u64::from(self.digits.get(i).copied().unwrap_or(0));
            let b = u64::from(other.digits.get(i).copied().unwrap_or(0));
            let v = a + b + carry;
            out.push((v & 0xffff_ffff) as u32);
            carry = v >> 32;
        }
        if carry > 0 {
            out.push(carry as u32);
        }
        Nat::normalized(out)
    }

    /// `self - other`, truncated at zero (Lean's `Nat.sub`).
    pub fn sub(&self, other: &Nat) -> Nat {
        if *self <= *other {
            return Nat::zero();
        }
        let mut out = Vec::with_capacity(self.digits.len());
        let mut borrow = 0i64;
        for (i, &d) in self.digits.iter().enumerate() {
            let b = i64::from(other.digits.get(i).copied().unwrap_or(0));
            let mut v = i64::from(d) - b - borrow;
            borrow = 0;
            if v < 0 {
                v += 1 << 32;
                borrow = 1;
            }
            out.push(v as u32);
        }
        Nat::normalized(out)
    }

    /// The value when it fits 64 bits.
    pub fn to_u64(&self) -> Option<u64> {
        match self.digits.as_slice() {
            [] => Some(0),
            [a] => Some(u64::from(*a)),
            [a, b] => Some(u64::from(*a) | (u64::from(*b) << 32)),
            _ => None,
        }
    }

    /// `self / d` and `self % d` for a small nonzero divisor.
    fn div_rem_small(&self, d: u32) -> (Nat, u32) {
        let mut out = vec![0u32; self.digits.len()];
        let mut rem = 0u64;
        for i in (0..self.digits.len()).rev() {
            let v = (rem << 32) | u64::from(self.digits[i]);
            out[i] = (v / u64::from(d)) as u32;
            rem = v % u64::from(d);
        }
        (Nat::normalized(out), rem as u32)
    }
}

impl From<u64> for Nat {
    fn from(v: u64) -> Nat {
        Nat::normalized(vec![(v & 0xffff_ffff) as u32, (v >> 32) as u32])
    }
}

impl PartialOrd for Nat {
    fn partial_cmp(&self, other: &Nat) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Nat {
    fn cmp(&self, other: &Nat) -> Ordering {
        self.digits
            .len()
            .cmp(&other.digits.len())
            .then_with(|| self.digits.iter().rev().cmp(other.digits.iter().rev()))
    }
}

impl fmt::Display for Nat {
    /// Decimal, as Lean prints a `Nat`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_zero() {
            return f.write_str("0");
        }
        let mut chunks = Vec::new();
        let mut n = self.clone();
        while !n.is_zero() {
            let (q, r) = n.div_rem_small(1_000_000_000);
            chunks.push(r);
            n = q;
        }
        let mut out = String::new();
        for (i, chunk) in chunks.iter().rev().enumerate() {
            if i == 0 {
                out.push_str(&chunk.to_string());
            } else {
                out.push_str(&format!("{chunk:09}"));
            }
        }
        f.write_str(&out)
    }
}

impl fmt::Debug for Nat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

// ------------------------------------------------------------------- `String.Internal`

/// `String.Internal.get s i`: the character at byte position `i`; the default character `'A'`
/// when `i` is past the end or not at a character boundary.
pub fn get(s: &str, i: usize) -> char {
    if s.is_char_boundary(i) {
        s[i..].chars().next().unwrap_or('A')
    } else {
        'A'
    }
}

/// `String.Internal.next s i`: `i` plus the UTF-8 size of [`get`]`(s, i)`.
pub fn next(s: &str, i: usize) -> usize {
    i + get(s, i).len_utf8()
}

/// `String.Internal.atEnd s i`.
pub fn at_end(s: &str, i: usize) -> bool {
    i >= s.len()
}

/// `String.Internal.nextWhile s p i`: from `i`, past every character satisfying `p`.
pub fn next_while(s: &str, p: impl Fn(char) -> bool, i: usize) -> usize {
    let mut i = i;
    while i < s.len() && p(get(s, i)) {
        i = next(s, i);
    }
    i
}

/// `String.Internal.extract s b e`: empty when `b ≥ e`, `b` is past the end or `b` is not a
/// boundary; otherwise from `b` to `e`, or to the end when `e` is past it or not a boundary.
pub fn extract(s: &str, b: usize, e: usize) -> &str {
    if b >= e || b >= s.len() || !s.is_char_boundary(b) {
        return "";
    }
    if e < s.len() && s.is_char_boundary(e) {
        &s[b..e]
    } else {
        &s[b..]
    }
}

/// `String.Internal.length`: the number of characters.
pub fn length(s: &str) -> usize {
    s.chars().count()
}

/// `Char.isDigit`: `0`-`9`.
fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// `c.toNat - '0'.toNat` for a decimal digit.
fn digit_value(c: char) -> u32 {
    c as u32 - '0' as u32
}

// ---------------------------------------------------------------------------- numerals

/// `decodeBinLitAux`.
fn decode_bin_lit_aux(s: &str, i: usize, val: Nat) -> Option<Nat> {
    let (mut i, mut val) = (i, val);
    loop {
        if at_end(s, i) {
            return Some(val);
        }
        match get(s, i) {
            '0' => val = val.mul_add(2, 0),
            '1' => val = val.mul_add(2, 1),
            '_' => {}
            _ => return None,
        }
        i = next(s, i);
    }
}

/// `decodeOctalLitAux`.
fn decode_octal_lit_aux(s: &str, i: usize, val: Nat) -> Option<Nat> {
    let (mut i, mut val) = (i, val);
    loop {
        if at_end(s, i) {
            return Some(val);
        }
        let c = get(s, i);
        if ('0'..='7').contains(&c) {
            val = val.mul_add(8, digit_value(c));
        } else if c != '_' {
            return None;
        }
        i = next(s, i);
    }
}

/// `decodeHexDigit`: the value of the hexadecimal digit at `i` and the position after it.
fn decode_hex_digit(s: &str, i: usize) -> Option<(u32, usize)> {
    let c = get(s, i);
    let i = next(s, i);
    match c {
        '0'..='9' => Some((c as u32 - '0' as u32, i)),
        'a'..='f' => Some((10 + c as u32 - 'a' as u32, i)),
        'A'..='F' => Some((10 + c as u32 - 'A' as u32, i)),
        _ => None,
    }
}

/// `decodeHexLitAux`.
fn decode_hex_lit_aux(s: &str, i: usize, val: Nat) -> Option<Nat> {
    let (mut i, mut val) = (i, val);
    loop {
        if at_end(s, i) {
            return Some(val);
        }
        match decode_hex_digit(s, i) {
            Some((d, j)) => {
                val = val.mul_add(16, d);
                i = j;
            }
            None if get(s, i) == '_' => i = next(s, i),
            None => return None,
        }
    }
}

/// `decodeDecimalLitAux`.
fn decode_decimal_lit_aux(s: &str, i: usize, val: Nat) -> Option<Nat> {
    let (mut i, mut val) = (i, val);
    loop {
        if at_end(s, i) {
            return Some(val);
        }
        let c = get(s, i);
        if is_digit(c) {
            val = val.mul_add(10, digit_value(c));
        } else if c != '_' {
            return None;
        }
        i = next(s, i);
    }
}

/// `decodeNatLitVal?`: decimal, `0x`/`0X`, `0b`/`0B`, `0o`/`0O`, with `_` anywhere after the
/// first character (and after the prefix).
pub fn decode_nat_lit_val(s: &str) -> Option<Nat> {
    let len = length(s);
    if len == 0 {
        return None;
    }
    let c = get(s, 0);
    if c == '0' {
        if len == 1 {
            return Some(Nat::zero());
        }
        match get(s, 1) {
            'x' | 'X' => decode_hex_lit_aux(s, 2, Nat::zero()),
            'b' | 'B' => decode_bin_lit_aux(s, 2, Nat::zero()),
            'o' | 'O' => decode_octal_lit_aux(s, 2, Nat::zero()),
            c if is_digit(c) => decode_decimal_lit_aux(s, 0, Nat::zero()),
            _ => None,
        }
    } else if is_digit(c) {
        decode_decimal_lit_aux(s, 0, Nat::zero())
    } else {
        None
    }
}

/// `isLit? litKind stx`: the atom text of a literal node of that kind
/// ([`Syntax::is_lit`]).
pub fn is_lit<'a>(lit_kind: &SyntaxNodeKind, stx: &'a Syntax) -> Option<&'a str> {
    stx.is_lit(lit_kind)
}

/// `isNatLit?`: the value of a `num` literal node.
pub fn is_nat_lit(stx: &Syntax) -> Option<Nat> {
    decode_nat_lit_val(is_lit(kinds::num_lit(), stx)?)
}

/// `isFieldIdx?`: the value of a `fieldIdx` literal node.
pub fn is_field_idx(stx: &Syntax) -> Option<Nat> {
    decode_nat_lit_val(is_lit(kinds::field_idx(), stx)?)
}

/// `Syntax.toNat` (and `TSyntax.getNat`): [`is_nat_lit`], zero when the node is not a numeral.
pub fn to_nat(stx: &Syntax) -> Nat {
    is_nat_lit(stx).unwrap_or_default()
}

/// The value of a scientific literal: `(n, sign, e)` stands for `n * 10^-e` when `sign`, else
/// `n * 10^e`.
pub type Scientific = (Nat, bool, Nat);

/// `decodeScientificLitVal?.decodeAfterExp`.
fn decode_after_exp(s: &str, i: usize, val: Nat, e: Nat, sign: bool) -> Option<Scientific> {
    let (mut i, mut exp) = (i, Nat::zero());
    loop {
        if at_end(s, i) {
            return Some(if sign {
                (val, sign, exp.add(&e))
            } else if exp >= e {
                (val, sign, exp.sub(&e))
            } else {
                (val, true, e.sub(&exp))
            });
        }
        let c = get(s, i);
        if is_digit(c) {
            exp = exp.mul_add(10, digit_value(c));
        } else if c != '_' {
            return None;
        }
        i = next(s, i);
    }
}

/// `decodeScientificLitVal?.decodeExp`.
fn decode_exp(s: &str, i: usize, val: Nat, e: Nat) -> Option<Scientific> {
    if at_end(s, i) {
        return None;
    }
    match get(s, i) {
        '-' => decode_after_exp(s, next(s, i), val, e, true),
        '+' => decode_after_exp(s, next(s, i), val, e, false),
        _ => decode_after_exp(s, i, val, e, false),
    }
}

/// `decodeScientificLitVal?.decodeAfterDot`.
fn decode_after_dot(s: &str, i: usize, val: Nat, e: Nat) -> Option<Scientific> {
    let (mut i, mut val, mut e) = (i, val, e);
    loop {
        if at_end(s, i) {
            return Some((val, true, e));
        }
        let c = get(s, i);
        if is_digit(c) {
            val = val.mul_add(10, digit_value(c));
            e = e.mul_add(1, 1);
        } else if c == 'e' || c == 'E' {
            return decode_exp(s, next(s, i), val, e);
        } else if c != '_' {
            return None;
        }
        i = next(s, i);
    }
}

/// `decodeScientificLitVal?`: `123`, `123.456`, `1.5e3`, `1e-2`, … with `_` separators.
pub fn decode_scientific_lit_val(s: &str) -> Option<Scientific> {
    if length(s) == 0 || !is_digit(get(s, 0)) {
        return None;
    }
    // `decode 0 0`.
    let (mut i, mut val) = (0, Nat::zero());
    loop {
        if at_end(s, i) {
            return None;
        }
        let c = get(s, i);
        if is_digit(c) {
            val = val.mul_add(10, digit_value(c));
        } else if c == '.' {
            return decode_after_dot(s, next(s, i), val, Nat::zero());
        } else if c == 'e' || c == 'E' {
            return decode_exp(s, next(s, i), val, Nat::zero());
        } else if c != '_' {
            return None;
        }
        i = next(s, i);
    }
}

/// `isScientificLit?`: the value of a `scientific` literal node.
pub fn is_scientific_lit(stx: &Syntax) -> Option<Scientific> {
    decode_scientific_lit_val(is_lit(kinds::scientific_lit(), stx)?)
}

// ------------------------------------------------------------------- strings and characters

/// `Char.ofNat`: the character with that code point, `'\0'` for a value that is none (a
/// surrogate or beyond U+10FFFF).
fn char_of_nat(v: u32) -> char {
    char::from_u32(v).unwrap_or('\0')
}

/// `decodeQuotedChar s i`: the escape that starts at `i` (after the backslash) and the position
/// after it. `\x` takes exactly two hexadecimal digits and `\u` exactly four (`\u{…}` is not an
/// escape of this version).
pub fn decode_quoted_char(s: &str, i: usize) -> Option<(char, usize)> {
    let c = get(s, i);
    let i = next(s, i);
    match c {
        '\\' => Some(('\\', i)),
        '"' => Some(('"', i)),
        '\'' => Some(('\'', i)),
        'r' => Some(('\r', i)),
        'n' => Some(('\n', i)),
        't' => Some(('\t', i)),
        'x' => {
            let (d1, i) = decode_hex_digit(s, i)?;
            let (d2, i) = decode_hex_digit(s, i)?;
            Some((char_of_nat(16 * d1 + d2), i))
        }
        'u' => {
            let (d1, i) = decode_hex_digit(s, i)?;
            let (d2, i) = decode_hex_digit(s, i)?;
            let (d3, i) = decode_hex_digit(s, i)?;
            let (d4, i) = decode_hex_digit(s, i)?;
            Some((char_of_nat(16 * (16 * (16 * d1 + d2) + d3) + d4), i))
        }
        _ => None,
    }
}

/// `decodeStringGap s i`: a gap after the backslash is one whitespace character
/// (`Char.isWhitespace`: space, tab, CR, LF) and every whitespace character after it; the
/// position after the gap.
pub fn decode_string_gap(s: &str, i: usize) -> Option<usize> {
    if !is_whitespace(get(s, i)) {
        return None;
    }
    Some(next_while(s, is_whitespace, next(s, i)))
}

/// `decodeStrLitAux s i acc`: the characters up to the closing quote; `None` when the text ends
/// first, or at a backslash that starts neither an escape nor a gap.
fn decode_str_lit_aux(s: &str, i: usize, acc: String) -> Option<String> {
    let (mut i, mut acc) = (i, acc);
    loop {
        let c = get(s, i);
        i = next(s, i);
        if c == '"' {
            return Some(acc);
        }
        if at_end(s, i) {
            return None;
        }
        if c == '\\' {
            if let Some((q, j)) = decode_quoted_char(s, i) {
                acc.push(q);
                i = j;
            } else if let Some(j) = decode_string_gap(s, i) {
                i = j;
            } else {
                return None;
            }
        } else {
            acc.push(c);
        }
    }
}

/// `decodeRawStrLitAux s i num`: counts the `#`s from `i`, then the text after the opening
/// quote up to `num + 1` bytes before the end.
fn decode_raw_str_lit_aux(s: &str, i: usize, num: usize) -> String {
    let (mut i, mut num) = (i, num);
    loop {
        let c = get(s, i);
        i = next(s, i);
        if c == '#' {
            num += 1;
        } else {
            return extract(s, i, s.len().saturating_sub(num + 1)).to_owned();
        }
    }
}

/// `decodeStrLit`: the value of the text of a string literal, raw (`r#"…"#`, the text starts
/// with `r`) or plain (decoded from byte 1, whatever the first character is).
pub fn decode_str_lit(s: &str) -> Option<String> {
    if get(s, 0) == 'r' {
        Some(decode_raw_str_lit_aux(s, 1, 0))
    } else {
        decode_str_lit_aux(s, 1, String::new())
    }
}

/// `isStrLit?`: the value of a `str` literal node.
pub fn is_str_lit(stx: &Syntax) -> Option<String> {
    decode_str_lit(is_lit(kinds::str_lit(), stx)?)
}

/// `decodeCharLit`: the character at byte 1, or the escape after a backslash there.
pub fn decode_char_lit(s: &str) -> Option<char> {
    let c = get(s, 1);
    if c == '\\' {
        decode_quoted_char(s, 2).map(|(c, _)| c)
    } else {
        Some(c)
    }
}

/// `isCharLit?`: the value of a `char` literal node.
pub fn is_char_lit(stx: &Syntax) -> Option<char> {
    decode_char_lit(is_lit(kinds::char_lit(), stx)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nat(text: &str) -> Option<String> {
        decode_nat_lit_val(text).map(|n| n.to_string())
    }

    #[test]
    fn naturals_have_any_size() {
        let big = Nat::from(u64::MAX).mul_add(1, 1);
        assert_eq!(big.to_string(), "18446744073709551616");
        assert_eq!(big.to_u64(), None);
        assert_eq!(big.sub(&Nat::from(1)).to_u64(), Some(u64::MAX));
        assert_eq!(Nat::from(3).sub(&Nat::from(5)), Nat::zero());
        assert_eq!(Nat::from(7).add(&Nat::from(5)).to_u64(), Some(12));
        assert!(Nat::from(2) < big && big > Nat::from(u64::MAX));
        assert_eq!(Nat::zero().to_string(), "0");
        assert_eq!(Nat::from(1_000_000_000).to_string(), "1000000000");
    }

    #[test]
    fn numerals_decode_as_lean_does() {
        assert_eq!(nat("1_000").as_deref(), Some("1000"));
        assert_eq!(nat("0x_1").as_deref(), Some("1"));
        assert_eq!(nat("0_1"), None);
        assert_eq!(nat("0z"), None);
        assert_eq!(nat(""), None);
        assert_eq!(
            nat("0xFFFFFFFFFFFFFFFFFFFF").as_deref(),
            Some("1208925819614629174706175")
        );
    }

    #[test]
    fn strings_decode_as_lean_does() {
        assert_eq!(decode_str_lit(r#""A""#).as_deref(), Some("A"));
        assert_eq!(decode_str_lit(r#""\u{41}""#), None);
        assert_eq!(decode_str_lit("\"a\\\t b\"").as_deref(), Some("ab"));
        assert_eq!(decode_str_lit("abc\"").as_deref(), Some("bc"));
        assert_eq!(decode_str_lit(""), None);
        assert_eq!(decode_str_lit("r##\"a\"#").as_deref(), Some(""));
        assert_eq!(decode_str_lit(r#""\uD800""#).as_deref(), Some("\0"));
    }

    #[test]
    fn string_positions_off_boundaries_are_the_reference_models() {
        let s = "é";
        assert_eq!(get(s, 1), 'A');
        assert_eq!(next(s, 1), 2);
        assert_eq!(extract(s, 1, 2), "");
        assert_eq!(extract("aéb", 0, 2), "aéb");
        assert_eq!(extract("ab", 0, 9), "ab");
    }
}
