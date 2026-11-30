//! Lean's tokenizer, one token at a time (D2).
//!
//! These functions follow `Lean/Parser/Basic.lean` of Lean v4.37.0-rc1
//! (`whitespace`, `tokenFnAux`, `identFnAux`, `mkIdResult`, `isToken`,
//! `numberFnAux`, `decimalNumberFn`, `charLitFnAux`, `strLitFnAux`,
//! `rawStrLitFnAux`, `nameLitAux`, `rawIdentFn`, `fieldIdxFn`) and
//! `Init/Meta/Defs.lean` (`isIdFirst`, `isIdRest`, `isLetterLike`,
//! `isSubScriptAlnum`).
//!
//! Every function works on the source as a slice of characters and returns
//! character offsets (the offsets OxiLean's spans use). Each one can be
//! called on its own at any offset: [`read_token`] decides what the token at
//! an offset is (identifier versus the longest token of the environment's
//! table, literals), [`read_raw_ident`] and [`read_field_idx`] are the
//! context-dependent readers that Lean's parser uses after a `.` (rule 9 of
//! the W6 lexical rules). [`crate::lexer::Lexer`] is a loop over these
//! functions plus that one piece of context.
//!
//! Deliberate differences from Lean, all of them in what is accepted, none
//! in where a token ends:
//! * a tab and a carriage return count as whitespace (Lean rejects them);
//! * `/-!` is skipped as a comment, as OxiLean did before (Lean reads the
//!   `/-!` token and its module-doc parser the rest);
//! * string and character escapes also accept OxiLean's `\u{…}` and `\0`.

use crate::notation_system::SyntaxEnv;

/// `isLetterLike` (`Init/Meta/Defs.lean:101`): the non-ASCII characters that
/// may start and continue an identifier.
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

/// `isSubScriptAlnum` (`Init/Meta/Defs.lean:114`): subscript digits and
/// letters, which may continue (not start) an identifier.
pub fn is_sub_script_alnum(c: char) -> bool {
    let v = c as u32;
    (0x2080..=0x2089).contains(&v)
        || (0x2090..=0x209c).contains(&v)
        || (0x1d62..=0x1d6a).contains(&v)
        || v == 0x2c7c
}

/// `isIdFirst`: an ASCII letter, `_`, or a letter-like character.
pub fn is_id_first(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || is_letter_like(c)
}

/// `isIdRest`: an ASCII letter or digit, `_`, `'`, `!`, `?`, a letter-like
/// character or a subscript letter or digit.
pub fn is_id_rest(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || c == '_'
        || c == '\''
        || c == '!'
        || c == '?'
        || is_letter_like(c)
        || is_sub_script_alnum(c)
}

/// `isIdBeginEscape`.
pub fn is_id_begin_escape(c: char) -> bool {
    c == '\u{ab}'
}

/// `isIdEndEscape`.
pub fn is_id_end_escape(c: char) -> bool {
    c == '\u{bb}'
}

/// What a lexeme is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LexemeKind {
    /// An identifier, possibly dotted (`Nat.succ_le`, `«a b».c`). The parts
    /// are in [`Lexeme::parts`].
    Ident,
    /// A token of the environment's token table (an atom, a keyword).
    Token,
    /// A natural number literal (decimal, `0b`, `0o`, `0x`).
    Nat,
    /// A scientific literal (`2.5`, `2.`, `1e3`).
    Scientific,
    /// A string literal, plain or raw (`r"…"`, `r#"…"#`).
    Str,
    /// A character literal.
    Char,
    /// A name literal (`` `foo.bar ``).
    NameLit,
    /// A field index after a `.` (`1` in `h.1`).
    FieldIdx,
    /// A lexical error with Lean's message (or the nearest OxiLean one).
    Error(String),
}

/// One part of a dotted identifier: its character range and whether it was
/// written with `«…»` (then the range covers the guillemets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdentPart {
    /// First character of the part.
    pub start: usize,
    /// One past the last character of the part.
    pub end: usize,
    /// Whether the part is an escaped `«…»` part.
    pub escaped: bool,
}

impl IdentPart {
    /// The name of the part: its text, without the guillemets of an escaped
    /// part.
    pub fn name(&self, src: &[char]) -> String {
        if self.escaped {
            src[self.start + 1..self.end - 1].iter().collect()
        } else {
            src[self.start..self.end].iter().collect()
        }
    }
}

/// A token as Lean's tokenizer reads it: kind and character range. A dotted
/// identifier is one lexeme (as it is one identifier for Lean); its parts
/// are listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lexeme {
    /// What the lexeme is.
    pub kind: LexemeKind,
    /// First character.
    pub start: usize,
    /// One past the last character (for an error, the position after the
    /// offending input, at least one character past `start`).
    pub end: usize,
    /// The parts of an identifier or name literal (empty otherwise).
    pub parts: Vec<IdentPart>,
}

impl Lexeme {
    fn simple(kind: LexemeKind, start: usize, end: usize) -> Lexeme {
        Lexeme {
            kind,
            start,
            end,
            parts: Vec::new(),
        }
    }
    fn error(msg: &str, start: usize, end: usize) -> Lexeme {
        Lexeme::simple(
            LexemeKind::Error(msg.to_string()),
            start,
            end.max(start + 1),
        )
    }
    /// The same lexeme reported from `start` (an error inside a token is
    /// reported at the token's start, as Lean's tokenizer does).
    fn starting_at(mut self, start: usize) -> Lexeme {
        self.start = start;
        self
    }
    /// The source text of the lexeme.
    pub fn text(&self, src: &[char]) -> String {
        src[self.start..self.end.min(src.len())].iter().collect()
    }
    /// Whether the lexeme is an error.
    pub fn is_error(&self) -> bool {
        matches!(self.kind, LexemeKind::Error(_))
    }
}

/// `whitespace`: skip spaces, newlines and comments from `pos`. Returns the
/// offset of the next token, or an error lexeme for an unterminated block
/// comment. `--` starts a line comment and `/-` a nested block comment;
/// `/--` (a doc comment) is a token and is not skipped. `---` is a line
/// comment like any `--` (Lean has no line doc comment).
pub fn skip_whitespace(src: &[char], mut pos: usize) -> Result<usize, Lexeme> {
    let at = |i: usize| src.get(i).copied();
    while let Some(c) = at(pos) {
        if c == ' ' || c == '\n' || c == '\t' || c == '\r' {
            pos += 1;
        } else if c == '-' && at(pos + 1) == Some('-') {
            while at(pos).is_some_and(|c| c != '\n') {
                pos += 1;
            }
        } else if c == '/' && at(pos + 1) == Some('-') {
            if at(pos + 2) == Some('-') {
                return Ok(pos);
            }
            let start = pos;
            pos += 2;
            let mut depth = 1usize;
            loop {
                match (at(pos), at(pos + 1)) {
                    (None, _) => return Err(Lexeme::error("unterminated comment", start, pos)),
                    (Some('-'), Some('/')) => {
                        pos += 2;
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    (Some('/'), Some('-')) => {
                        pos += 2;
                        depth += 1;
                    }
                    _ => pos += 1,
                }
            }
        } else {
            return Ok(pos);
        }
    }
    Ok(pos)
}

/// Read the (dotted) identifier at `pos`, as `identFnAux` does: parts of
/// `isIdFirst isIdRest*` or `«…»`, joined by a `.` that is directly followed
/// by the start of another part. `Err` for an unterminated escape. The
/// caller has checked that `pos` starts an identifier.
fn read_ident_parts(src: &[char], mut pos: usize) -> Result<(Vec<IdentPart>, usize), Lexeme> {
    let mut parts = Vec::new();
    loop {
        let start = pos;
        let c = src.get(pos).copied();
        if c.is_some_and(is_id_begin_escape) {
            pos += 1;
            while src.get(pos).is_some_and(|c| !is_id_end_escape(*c)) {
                pos += 1;
            }
            if pos >= src.len() {
                return Err(Lexeme::error(
                    "unterminated identifier escape",
                    start,
                    src.len(),
                ));
            }
            pos += 1;
            parts.push(IdentPart {
                start,
                end: pos,
                escaped: true,
            });
        } else if c.is_some_and(is_id_first) {
            pos += 1;
            while src.get(pos).copied().is_some_and(is_id_rest) {
                pos += 1;
            }
            parts.push(IdentPart {
                start,
                end: pos,
                escaped: false,
            });
        } else {
            // Only reachable for the first part, which the caller checked.
            return Err(Lexeme::error("identifier expected", start, start + 1));
        }
        // `isIdCont`: a `.` directly followed by the start of another part.
        let continues = src.get(pos) == Some(&'.')
            && src
                .get(pos + 1)
                .is_some_and(|c| is_id_first(*c) || is_id_begin_escape(*c));
        if !continues {
            return Ok((parts, pos));
        }
        pos += 1;
    }
}

/// `rawIdentFn`: the (dotted) identifier at `pos`, reading keywords and
/// tokens as identifiers (the token table is not consulted). `None` when no
/// identifier starts at `pos`.
pub fn read_raw_ident(src: &[char], pos: usize) -> Option<Lexeme> {
    let c = *src.get(pos)?;
    if !(is_id_first(c) || is_id_begin_escape(c)) {
        return None;
    }
    Some(match read_ident_parts(src, pos) {
        Ok((parts, end)) => Lexeme {
            kind: LexemeKind::Ident,
            start: pos,
            end,
            parts,
        },
        Err(e) => e.starting_at(pos),
    })
}

/// `fieldIdxFn`: a field index (`[1-9][0-9]*`) at `pos`. `None` when none
/// starts there (a field index never starts with `0`).
pub fn read_field_idx(src: &[char], pos: usize) -> Option<Lexeme> {
    let c = *src.get(pos)?;
    if !c.is_ascii_digit() || c == '0' {
        return None;
    }
    let mut end = pos + 1;
    while src.get(end).is_some_and(|c| c.is_ascii_digit()) {
        end += 1;
    }
    Some(Lexeme::simple(LexemeKind::FieldIdx, pos, end))
}

/// `takeDigitsFn`: `('_'* digit)*` from `pos`; with `need_digit`, at least
/// one digit. Returns the end, or the position of the missing digit.
fn take_digits(
    src: &[char],
    mut pos: usize,
    is_digit: fn(char) -> bool,
    mut need_digit: bool,
) -> Result<usize, usize> {
    loop {
        match src.get(pos).copied() {
            Some('_') => {
                need_digit = true;
                pos += 1;
            }
            Some(c) if is_digit(c) => {
                need_digit = false;
                pos += 1;
            }
            _ => return if need_digit { Err(pos) } else { Ok(pos) },
        }
    }
}

/// The digits of a base (`0b`, `0o`, `0x`).
type DigitClass = fn(char) -> bool;

/// `numberFnAux`: a number literal at `pos` (an ASCII digit).
fn read_number(src: &[char], start: usize) -> Lexeme {
    let at = |i: usize| src.get(i).copied();
    if at(start) == Some('0') {
        let radix: Option<(DigitClass, &str)> = match at(start + 1) {
            Some('b' | 'B') => Some((|c| c == '0' || c == '1', "binary number")),
            Some('o' | 'O') => Some((|c| ('0'..='7').contains(&c), "octal number")),
            Some('x' | 'X') => Some((|c| c.is_ascii_hexdigit(), "hexadecimal number")),
            _ => None,
        };
        if let Some((is_digit, what)) = radix {
            return match take_digits(src, start + 2, is_digit, true) {
                Ok(end) => Lexeme::simple(LexemeKind::Nat, start, end),
                Err(at) => Lexeme::error(&format!("expected {what}"), start, at),
            };
        }
    }
    let end = match take_digits(src, start, |c| c.is_ascii_digit(), false) {
        Ok(end) => end,
        Err(at) => return Lexeme::error("expected decimal number", start, at),
    };
    match at(end) {
        // `2..5`: the number ends before `..`.
        Some('.') if at(end + 1) == Some('.') => Lexeme::simple(LexemeKind::Nat, start, end),
        Some('.' | 'e' | 'E') => read_scientific(src, start, end),
        _ => Lexeme::simple(LexemeKind::Nat, start, end),
    }
}

/// `decimalNumberFn.parseScientific`: the optional `.digits` and exponent
/// after the integer part `start..pos`.
fn read_scientific(src: &[char], start: usize, mut pos: usize) -> Lexeme {
    let at = |i: usize| src.get(i).copied();
    let mut bare_dot = false;
    if at(pos) == Some('.') {
        pos += 1;
        if at(pos).is_some_and(|c| c.is_ascii_digit()) {
            match take_digits(src, pos, |c| c.is_ascii_digit(), false) {
                Ok(end) => pos = end,
                Err(at) => return Lexeme::error("expected decimal number", start, at),
            }
        } else {
            bare_dot = true;
        }
    }
    match at(pos) {
        Some('e' | 'E') => {
            let mut i = pos + 1;
            if matches!(at(i), Some('-' | '+')) {
                i += 1;
            }
            if !at(i).is_some_and(|c| c.is_ascii_digit()) {
                return Lexeme::error("missing exponent digits in scientific literal", start, i);
            }
            match take_digits(src, i, |c| c.is_ascii_digit(), false) {
                Ok(end) => Lexeme::simple(LexemeKind::Scientific, start, end),
                Err(at) => Lexeme::error("expected decimal number", start, at),
            }
        }
        Some(c) if bare_dot && (is_id_first(c) || is_id_begin_escape(c)) => Lexeme::error(
            "unexpected identifier after decimal point; consider parenthesizing the number",
            start,
            pos,
        ),
        _ => Lexeme::simple(LexemeKind::Scientific, start, pos),
    }
}

/// `quotedCharCoreFn`: the escape after a `\` at `pos` (the character after
/// the backslash). Returns the end of the escape. Lean's escapes (`\\ \" \'
/// \r \n \t`, `\xHH`, `\uHHHH`, and in strings a newline gap) plus
/// OxiLean's `\u{H…}` and `\0`.
fn read_escape(src: &[char], pos: usize, in_string: bool) -> Result<usize, usize> {
    let at = |i: usize| src.get(i).copied();
    let hex = |i: usize| at(i).is_some_and(|c| c.is_ascii_hexdigit());
    match at(pos) {
        Some('\\' | '"' | '\'' | 'r' | 'n' | 't' | '0') => Ok(pos + 1),
        Some('x') => {
            if hex(pos + 1) && hex(pos + 2) {
                Ok(pos + 3)
            } else {
                Err(pos + 1)
            }
        }
        Some('u') if at(pos + 1) == Some('{') => {
            let mut i = pos + 2;
            while hex(i) {
                i += 1;
            }
            if i > pos + 2 && at(i) == Some('}') {
                Ok(i + 1)
            } else {
                Err(i)
            }
        }
        Some('u') => {
            if (1..=4).all(|k| hex(pos + k)) {
                Ok(pos + 5)
            } else {
                Err(pos + 1)
            }
        }
        Some('\n') if in_string => {
            // A string gap: newline, then whitespace.
            let mut i = pos + 1;
            while at(i).is_some_and(|c| c == ' ' || c == '\t' || c == '\r') {
                i += 1;
            }
            Ok(i)
        }
        _ => Err(pos),
    }
}

/// `strLitFnAux`: a string literal whose opening `"` is at `start`.
fn read_string(src: &[char], start: usize) -> Lexeme {
    let mut pos = start + 1;
    loop {
        match src.get(pos).copied() {
            None => return Lexeme::error("unterminated string literal", start, src.len()),
            Some('"') => return Lexeme::simple(LexemeKind::Str, start, pos + 1),
            Some('\\') => match read_escape(src, pos + 1, true) {
                Ok(end) => pos = end,
                Err(at) => return Lexeme::error("invalid escape sequence", start, at),
            },
            Some(_) => pos += 1,
        }
    }
}

/// `charLitFnAux`: a character literal whose opening `'` is at `start`.
fn read_char(src: &[char], start: usize) -> Lexeme {
    let mut pos = start + 1;
    match src.get(pos).copied() {
        None => return Lexeme::error("unterminated character literal", start, pos),
        Some('\\') => match read_escape(src, pos + 1, false) {
            Ok(end) => pos = end,
            Err(at) => return Lexeme::error("invalid escape sequence", start, at),
        },
        Some(_) => pos += 1,
    }
    if src.get(pos) == Some(&'\'') {
        Lexeme::simple(LexemeKind::Char, start, pos + 1)
    } else {
        Lexeme::error("missing end of character literal", start, pos)
    }
}

/// `isRawStrLitStart`: after an `r` at `pos - 1`, `#`* then `"`.
fn raw_string_starts(src: &[char], mut pos: usize) -> bool {
    while src.get(pos) == Some(&'#') {
        pos += 1;
    }
    src.get(pos) == Some(&'"')
}

/// `rawStrLitFnAux`: a raw string literal whose `r` is at `start`.
fn read_raw_string(src: &[char], start: usize) -> Lexeme {
    let mut pos = start + 1;
    let mut hashes = 0usize;
    while src.get(pos) == Some(&'#') {
        hashes += 1;
        pos += 1;
    }
    pos += 1; // the opening `"`
    loop {
        match src.get(pos).copied() {
            None => return Lexeme::error("unterminated raw string literal", start, src.len()),
            Some('"') => {
                let closing = (1..=hashes).all(|k| src.get(pos + k) == Some(&'#'));
                if closing {
                    return Lexeme::simple(LexemeKind::Str, start, pos + 1 + hashes);
                }
                pos += 1;
            }
            Some(_) => pos += 1,
        }
    }
}

/// `tokenFnAux`: the token at `pos`, which must not be whitespace (call
/// [`skip_whitespace`] first). `None` at the end of the input.
///
/// A string, character, number, name literal or raw string is read by its
/// own rule. Otherwise the longest token of `env`'s table at `pos` is
/// compared with the identifier that starts there (if one does): the whole
/// dotted identifier is read, and the token wins when it is at least as long
/// (`isToken` compares UTF-8 byte lengths; both are prefixes of the same
/// input, so comparing their lengths in characters is the same test). A
/// character that starts neither is an error ("token expected").
pub fn read_token(src: &[char], pos: usize, env: &SyntaxEnv) -> Option<Lexeme> {
    let c = *src.get(pos)?;
    let next = src.get(pos + 1).copied();
    if c == '"' {
        return Some(read_string(src, pos));
    }
    if c == '\'' && next != Some('\'') {
        return Some(read_char(src, pos));
    }
    if c.is_ascii_digit() {
        return Some(read_number(src, pos));
    }
    if c == '`' && next.is_some_and(|n| is_id_first(n) || is_id_begin_escape(n)) {
        return Some(match read_ident_parts(src, pos + 1) {
            Ok((parts, end)) => Lexeme {
                kind: LexemeKind::NameLit,
                start: pos,
                end,
                parts,
            },
            Err(e) => e.starting_at(pos),
        });
    }
    if c == 'r' && raw_string_starts(src, pos + 1) {
        return Some(read_raw_string(src, pos));
    }
    // `/--` (a doc comment) is a token of Lean's table; OxiLean's lexer
    // reads the comment itself.
    if src[pos..].starts_with(&['/', '-', '-']) {
        return Some(Lexeme::simple(LexemeKind::Token, pos, pos + 3));
    }
    let token = env.longest_token(&src[pos..]);
    if is_id_first(c) || is_id_begin_escape(c) {
        let (parts, end) = match read_ident_parts(src, pos) {
            Ok(r) => r,
            Err(e) => return Some(e.starting_at(pos)),
        };
        return Some(match token {
            Some(len) if pos + len >= end => Lexeme::simple(LexemeKind::Token, pos, pos + len),
            _ => Lexeme {
                kind: LexemeKind::Ident,
                start: pos,
                end,
                parts,
            },
        });
    }
    Some(match token {
        Some(len) => Lexeme::simple(LexemeKind::Token, pos, pos + len),
        None => Lexeme::error("token expected", pos, pos + 1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(src: &str) -> Vec<(LexemeKind, String)> {
        let env = SyntaxEnv::core();
        let chars: Vec<char> = src.chars().collect();
        let mut out = Vec::new();
        let mut pos = 0;
        loop {
            pos = match skip_whitespace(&chars, pos) {
                Ok(p) => p,
                Err(e) => {
                    out.push((e.kind.clone(), e.text(&chars)));
                    break;
                }
            };
            let Some(l) = read_token(&chars, pos, &env) else {
                break;
            };
            out.push((l.kind.clone(), l.text(&chars)));
            if l.is_error() {
                break;
            }
            pos = l.end;
        }
        out
    }

    fn texts(src: &str) -> Vec<String> {
        lex(src).into_iter().map(|(_, t)| t).collect()
    }

    #[test]
    fn identifier_characters_are_leans() {
        assert!(is_id_first('\u{3b1}'));
        assert!(!is_id_first('\u{3bb}'));
        assert!(!is_id_first('\u{3a0}'));
        assert!(!is_id_first('\u{3a3}'));
        assert!(is_id_first('\u{2115}'));
        assert!(is_id_first('\u{1d55c}'));
        assert!(!is_id_first('\u{d7}'));
        assert!(!is_id_first('\u{430}'));
        assert!(!is_id_first('\u{2080}'));
        assert!(is_id_rest('\u{2080}'));
        assert!(is_id_rest('\u{1d62}'));
        assert!(!is_id_rest('\u{1d40}'));
        assert!(!is_id_rest('\u{b2}'));
        assert!(is_id_rest('!') && is_id_rest('?') && is_id_rest('\''));
    }

    #[test]
    fn dotted_identifiers_are_one_lexeme() {
        assert_eq!(texts("Nat.succ_le h.symm"), ["Nat.succ_le", "h.symm"]);
        assert_eq!(texts("h.1"), ["h", ".", "1"]);
        assert_eq!(texts("x.\u{ab}a b\u{bb}.c"), ["x.\u{ab}a b\u{bb}.c"]);
    }

    #[test]
    fn superscripts_end_an_identifier() {
        assert_eq!(texts("x\u{207b}\u{b9}"), ["x", "\u{207b}\u{b9}"]);
    }

    #[test]
    fn numbers_follow_lean() {
        assert_eq!(texts("2..5"), ["2", "..", "5"]);
        assert_eq!(lex("2.5")[0].0, LexemeKind::Scientific);
        assert_eq!(lex("2.")[0].0, LexemeKind::Scientific);
        assert_eq!(lex("1e3")[0].0, LexemeKind::Scientific);
        assert!(lex("2e")[0].1.starts_with('2'));
        assert!(matches!(lex("2e")[0].0, LexemeKind::Error(_)));
        assert!(matches!(lex("2.x")[0].0, LexemeKind::Error(_)));
        assert!(matches!(lex("0x")[0].0, LexemeKind::Error(_)));
        assert_eq!(texts("0xff_ff 1_000"), ["0xff_ff", "1_000"]);
    }

    #[test]
    fn two_primes_are_not_a_character_literal() {
        assert_eq!(lex("'a'")[0].0, LexemeKind::Char);
        assert!(matches!(lex("'ab'")[0].0, LexemeKind::Error(_)));
        assert!(matches!(lex("''")[0].0, LexemeKind::Error(_)));
        assert_eq!(texts("f''"), ["f''"]);
    }

    #[test]
    fn block_comments_nest() {
        assert_eq!(texts("a /- x /- y -/ z -/ b"), ["a", "b"]);
        assert!(matches!(lex("a /- x")[1].0, LexemeKind::Error(_)));
    }

    #[test]
    fn literals_of_other_kinds() {
        assert_eq!(lex("`foo.bar")[0].0, LexemeKind::NameLit);
        assert_eq!(texts("r#\"a\"b\"# x"), ["r#\"a\"b\"#", "x"]);
        assert_eq!(texts("r x"), ["r", "x"]);
    }
}
