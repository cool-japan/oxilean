//! Literals (`Lean/Parser/Basic.lean`): strings with escapes and gaps, raw strings, characters
//! and numbers in all bases and the scientific form.
//!
//! A literal is a node of its kind with one atom, the source text (`Syntax.mkLit`); its value is
//! not decoded here. The error rules are Lean's, including where an error leaves the position and
//! how many `missing` it pushes: some functions go on after an error (`takeDigitsFn` and the
//! scientific suffix do not look at the error of the step before), exactly as in Lean.

use super::basic::{hex_digit_fn, token_info};
use super::classes::{is_digit, is_hex_digit, is_quotable_char_default, is_whitespace};
use super::trivia::whitespace;
use crate::name::{is_id_begin_escape, is_id_first};
use crate::parser::{ParserContext, ParserState};
use crate::syntax::{kinds, BytePos, Syntax, SyntaxNodeKind};

/// `mkNodeToken n startPos includeWhitespace`: unless there is an error, pushes the literal
/// `(n "text")` for the text from `start_pos` to the current position, with the whitespace after
/// it as trailing whitespace when `include_whitespace` (an error in that whitespace is left in the
/// state, and the literal is pushed all the same).
pub fn mk_node_token(
    kind: &SyntaxNodeKind,
    start_pos: BytePos,
    include_whitespace: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    if s.has_error() {
        return;
    }
    let stop_pos = s.pos;
    let val = c.input.extract(start_pos, stop_pos).to_owned();
    if include_whitespace {
        whitespace(c, s);
    }
    let info = token_info(c, start_pos, stop_pos, s.pos);
    s.push_syntax(Syntax::mk_lit(kind.clone(), &val, info));
}

/// `stringGapFn seenNewline`: the whitespace after `\` in a string (a gap). It must contain exactly
/// one line feed; it ends at the first character that is not whitespace.
pub fn string_gap_fn(seen_newline: bool, c: &ParserContext, s: &mut ParserState) {
    let mut seen_newline = seen_newline;
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            // `strLitFnAux` reports the end of the input.
            return;
        }
        let curr = c.input.get(i);
        if curr == '\n' {
            if seen_newline {
                s.mk_unexpected_error(
                    "unexpected additional newline in string gap",
                    Vec::new(),
                    true,
                );
                return;
            }
            seen_newline = true;
            s.next(&c.input, i);
        } else if is_whitespace(curr) {
            s.next(&c.input, i);
        } else if seen_newline {
            return;
        } else {
            s.mk_unexpected_error("expecting newline in string gap", Vec::new(), true);
            return;
        }
    }
}

/// `quotedCharCoreFn isQuotable inString`: what follows a `\`: a quotable character, `x` and two
/// hexadecimal digits, `u` and four, or (in a string) a line feed that starts a gap.
pub fn quoted_char_core_fn(
    is_quotable: impl Fn(char) -> bool,
    in_string: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let i = s.pos;
    if c.input.at_end(i) {
        s.mk_eoi_error(Vec::new());
        return;
    }
    let curr = c.input.get(i);
    if is_quotable(curr) {
        s.next(&c.input, i);
    } else if curr == 'x' || curr == 'u' {
        s.next(&c.input, i);
        let digits = if curr == 'x' { 2 } else { 4 };
        for _ in 0..digits {
            hex_digit_fn(c, s);
            if s.has_error() {
                return;
            }
        }
    } else if in_string && curr == '\n' {
        string_gap_fn(false, c, s);
    } else {
        s.mk_unexpected_error("invalid escape sequence", Vec::new(), true);
    }
}

/// `quotedCharFn`: an escape of a character literal (no gaps).
pub fn quoted_char_fn(c: &ParserContext, s: &mut ParserState) {
    quoted_char_core_fn(is_quotable_char_default, false, c, s);
}

/// `quotedStringFn`: an escape of a string literal (gaps allowed).
pub fn quoted_string_fn(c: &ParserContext, s: &mut ParserState) {
    quoted_char_core_fn(is_quotable_char_default, true, c, s);
}

/// `charLitFnAux startPos`: the rest of a character literal after its opening `'`.
pub fn char_lit_fn_aux(start_pos: BytePos, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    if c.input.at_end(i) {
        s.mk_eoi_error(Vec::new());
        return;
    }
    let curr = c.input.get(i);
    s.next(&c.input, i);
    if curr == '\\' {
        quoted_char_fn(c, s);
    }
    if s.has_error() {
        return;
    }
    // Unchecked: at the end of the input this reads 'A' and steps one byte past the end.
    let i = s.pos;
    let curr = c.input.get(i);
    s.next(&c.input, i);
    if curr == '\'' {
        mk_node_token(kinds::char_lit(), start_pos, true, c, s);
    } else {
        s.mk_unexpected_error("missing end of character literal", Vec::new(), true);
    }
}

/// `strLitFnAux startPos includeWhitespace`: the rest of a string literal after its opening `"`.
/// At the end of the input: `unterminated string literal` at `start_pos`.
pub fn str_lit_fn_aux(
    start_pos: BytePos,
    include_whitespace: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            s.mk_unexpected_error_at("unterminated string literal", start_pos);
            return;
        }
        let curr = c.input.get(i);
        s.next(&c.input, i);
        if curr == '"' {
            mk_node_token(kinds::str_lit(), start_pos, include_whitespace, c, s);
            return;
        } else if curr == '\\' {
            quoted_string_fn(c, s);
            if s.has_error() {
                return;
            }
        }
    }
}

/// `isRawStrLitStart c i`: whether `#…#"` (zero or more `#`) starts at `i` (the position after
/// an `r`).
pub fn is_raw_str_lit_start(c: &ParserContext, i: BytePos) -> bool {
    let mut i = i;
    loop {
        if c.input.at_end(i) {
            return false;
        }
        let curr = c.input.get(i);
        if curr == '#' {
            i = c.input.next(i);
        } else {
            return curr == '"';
        }
    }
}

/// The states of `rawStrLitFnAux`.
#[derive(Clone, Copy)]
enum RawState {
    /// `initState num`: reading the `#`s after the `r`.
    Init(usize),
    /// `normalState num`: inside the string.
    Normal(usize),
    /// `closingState num closingNum`: after a `"`, `closingNum` `#`s seen.
    Closing(usize, usize),
}

/// `rawStrLitFnAux startPos`: a raw string literal `r#…#"…"#…#` whose `r` is at `start_pos`, the
/// state being just after the `r`. At the end of the input: `unterminated raw string literal` at
/// `start_pos`.
pub fn raw_str_lit_fn_aux(start_pos: BytePos, c: &ParserContext, s: &mut ParserState) {
    let mut state = RawState::Init(0);
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            break;
        }
        let curr = c.input.get(i);
        s.next(&c.input, i);
        state = match state {
            RawState::Init(num) => {
                if curr == '#' {
                    RawState::Init(num + 1)
                } else if curr == '"' {
                    RawState::Normal(num)
                } else {
                    // Cannot happen after `isRawStrLitStart`.
                    break;
                }
            }
            RawState::Normal(num) => {
                if curr != '"' {
                    RawState::Normal(num)
                } else if num == 0 {
                    mk_node_token(kinds::str_lit(), start_pos, true, c, s);
                    return;
                } else {
                    RawState::Closing(num, 0)
                }
            }
            RawState::Closing(num, closing) => {
                if curr == '#' {
                    if closing + 1 == num {
                        mk_node_token(kinds::str_lit(), start_pos, true, c, s);
                        return;
                    }
                    RawState::Closing(num, closing + 1)
                } else if curr == '"' {
                    RawState::Closing(num, 0)
                } else {
                    RawState::Normal(num)
                }
            }
        };
    }
    s.mk_unexpected_error_at("unterminated raw string literal", start_pos);
}

/// `takeDigitsFn isDigit expecting needDigit`: `many (many '_' >> many1 digit)`; with
/// `need_digit` the result must not be empty. An `_` must be followed by a digit.
pub fn take_digits_fn(
    is_digit_of_base: impl Fn(char) -> bool,
    expecting: &str,
    need_digit: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let mut need_digit = need_digit;
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            if need_digit {
                s.mk_eoi_error(vec![expecting.to_owned()]);
            }
            return;
        }
        let curr = c.input.get(i);
        if curr == '_' {
            need_digit = true;
            s.next(&c.input, i);
        } else if is_digit_of_base(curr) {
            need_digit = false;
            s.next(&c.input, i);
        } else {
            if need_digit {
                s.mk_unexpected_error("unexpected character", vec![expecting.to_owned()], true);
            }
            return;
        }
    }
}

fn take_decimal_digits(c: &ParserContext, s: &mut ParserState) {
    take_digits_fn(is_digit, "decimal number", false, c, s);
}

/// `decimalNumberFn startPos includeWhitespace`: a decimal numeral or a scientific literal whose
/// first digit has been read.
pub fn decimal_number_fn(
    start_pos: BytePos,
    include_whitespace: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    take_decimal_digits(c, s);
    let i = s.pos;
    if c.input.at_end(i) {
        // Lean passes `true` here, whatever `includeWhitespace` is.
        mk_node_token(kinds::num_lit(), start_pos, true, c, s);
        return;
    }
    let curr = c.input.get(i);
    let j = c.input.next(i);
    if !c.input.at_end(j) && curr == '.' && c.input.get(j) == '.' {
        mk_node_token(kinds::num_lit(), start_pos, include_whitespace, c, s);
    } else if curr == '.' || curr == 'e' || curr == 'E' {
        // parseScientific
        let has_bare_dot = parse_opt_dot(c, s);
        parse_opt_exp(start_pos, has_bare_dot, c, s);
        mk_node_token(kinds::scientific_lit(), start_pos, include_whitespace, c, s);
    } else {
        mk_node_token(kinds::num_lit(), start_pos, include_whitespace, c, s);
    }
}

/// `decimalNumberFn.parseOptDot`: an optional `.` and digits; `true` for a bare dot (no digit
/// after it).
fn parse_opt_dot(c: &ParserContext, s: &mut ParserState) -> bool {
    let i = s.pos;
    if c.input.get(i) != '.' {
        return false;
    }
    let i = c.input.next(i);
    s.set_pos(i);
    if is_digit(c.input.get(i)) {
        take_decimal_digits(c, s);
        false
    } else {
        true
    }
}

/// `decimalNumberFn.parseOptExp`: an optional exponent; after a bare dot, an identifier is an
/// error reported at the start of the number.
fn parse_opt_exp(start_pos: BytePos, has_bare_dot: bool, c: &ParserContext, s: &mut ParserState) {
    if c.input.at_end(s.pos) {
        return;
    }
    let curr = c.input.get(s.pos);
    if curr == 'e' || curr == 'E' {
        let mut i = c.input.next(s.pos);
        let sign = c.input.get(i);
        if sign == '-' || sign == '+' {
            i = c.input.next(i);
        }
        if is_digit(c.input.get(i)) {
            s.set_pos(i);
            take_decimal_digits(c, s);
        } else {
            s.mk_unexpected_error(
                "missing exponent digits in scientific literal",
                Vec::new(),
                true,
            );
        }
    } else if has_bare_dot && (is_id_first(curr) || is_id_begin_escape(curr)) {
        s.set_pos(start_pos);
        s.mk_unexpected_error(
            "unexpected identifier after decimal point; consider parenthesizing the number",
            Vec::new(),
            true,
        );
    }
}

/// `binNumberFn startPos includeWhitespace`: the digits of `0b…`.
pub fn bin_number_fn(
    start_pos: BytePos,
    include_whitespace: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    take_digits_fn(|ch| ch == '0' || ch == '1', "binary number", true, c, s);
    mk_node_token(kinds::num_lit(), start_pos, include_whitespace, c, s);
}

/// `octalNumberFn startPos includeWhitespace`: the digits of `0o…`.
pub fn octal_number_fn(
    start_pos: BytePos,
    include_whitespace: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    take_digits_fn(|ch| ('0'..='7').contains(&ch), "octal number", true, c, s);
    mk_node_token(kinds::num_lit(), start_pos, include_whitespace, c, s);
}

/// `hexNumberFn startPos includeWhitespace kind`: the digits of `0x…` (kind `num`), or a bare
/// hexadecimal number (kind `hexnum`, [`super::leaves::hexnum_fn`]).
pub fn hex_number_fn(
    start_pos: BytePos,
    include_whitespace: bool,
    kind: &SyntaxNodeKind,
    c: &ParserContext,
    s: &mut ParserState,
) {
    take_digits_fn(is_hex_digit, "hexadecimal number", true, c, s);
    mk_node_token(kind, start_pos, include_whitespace, c, s);
}

/// `numberFnAux includeWhitespace`: a numeral in any base, or a scientific literal (`numeral`
/// expected when no digit starts here).
pub fn number_fn_aux(include_whitespace: bool, c: &ParserContext, s: &mut ParserState) {
    let start_pos = s.pos;
    if c.input.at_end(start_pos) {
        s.mk_eoi_error(Vec::new());
        return;
    }
    let curr = c.input.get(start_pos);
    if curr == '0' {
        let i = c.input.next(start_pos);
        let curr = c.input.get(i);
        if curr == 'b' || curr == 'B' {
            s.next(&c.input, i);
            bin_number_fn(start_pos, include_whitespace, c, s);
        } else if curr == 'o' || curr == 'O' {
            s.next(&c.input, i);
            octal_number_fn(start_pos, include_whitespace, c, s);
        } else if curr == 'x' || curr == 'X' {
            s.next(&c.input, i);
            hex_number_fn(start_pos, include_whitespace, kinds::num_lit(), c, s);
        } else {
            s.set_pos(i);
            decimal_number_fn(start_pos, include_whitespace, c, s);
        }
    } else if is_digit(curr) {
        s.next(&c.input, start_pos);
        decimal_number_fn(start_pos, include_whitespace, c, s);
    } else {
        s.mk_error("numeral");
    }
}
