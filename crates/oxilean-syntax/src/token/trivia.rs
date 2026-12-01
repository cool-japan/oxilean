//! Trivia: whitespace and comments (`whitespace`, `finishCommentBlock`,
//! `Lean/Parser/Basic.lean`).
//!
//! The token functions read the trivia **after** a token and store it as the token's trailing
//! whitespace; the leading whitespace of a token is empty when the reader builds it (Lean fills it
//! in later, `updateLeading`). What is trivia:
//!
//! * the whitespace characters of Lean (`' '`, `'\n'`); a tab and a carriage return are **errors**
//!   (`tabs are not allowed; …`, `isolated carriage returns are not allowed`), reported without
//!   pushing anything, at the character;
//! * a line comment `--` up to the line feed (the line feed is whitespace again);
//! * a block comment `/- … -/`, nested; inside comments any character is allowed;
//! * **not** `/--` and `/-!`: these are tokens (documentation comments), the trivia ends before
//!   them.

use super::basic::take_until_fn;
use super::classes::is_whitespace;
use super::faults::{active, Fault};
use crate::parser::{ParserContext, ParserState};

fn is_trivia_space(c: char) -> bool {
    if active(Fault::UnicodeWhitespace) {
        return c.is_whitespace();
    }
    is_whitespace(c)
}

/// `finishCommentBlock (pushMissingOnError) nesting`: the rest of a block comment whose opening
/// `/-` has been read, `nesting` levels deep. `-/` closes a level, `/-` opens one. At the end of
/// the input: `unterminated comment` at the end, with `missing` pushed if `push_missing_on_error`.
pub fn finish_comment_block(
    push_missing_on_error: bool,
    nesting: usize,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let mut nesting = nesting;
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            break;
        }
        let curr = c.input.get(i);
        let i = c.input.next(i);
        if curr == '-' {
            if c.input.at_end(i) {
                break;
            }
            if c.input.get(i) == '/' {
                // "-/": the end of one level.
                s.next(&c.input, i);
                if nesting == 1 {
                    return;
                }
                nesting -= 1;
            } else {
                s.set_pos(i);
            }
        } else if curr == '/' {
            if c.input.at_end(i) {
                break;
            }
            if c.input.get(i) == '-' {
                s.next(&c.input, i);
                nesting += 1;
            } else {
                s.set_pos(i);
            }
        } else {
            s.set_pos(i);
        }
    }
    s.mk_unexpected_error("unterminated comment", Vec::new(), push_missing_on_error);
}

/// `whitespace`: skips whitespace and comments (see the [module documentation](self)). Errors
/// (tab, carriage return, unterminated comment) push nothing.
pub fn whitespace(c: &ParserContext, s: &mut ParserState) {
    loop {
        let i = s.pos;
        if c.input.at_end(i) {
            return;
        }
        let curr = c.input.get(i);
        if curr == '\t' {
            s.mk_unexpected_error(
                "tabs are not allowed; please configure your editor to expand them",
                Vec::new(),
                false,
            );
            return;
        } else if curr == '\r' {
            s.mk_unexpected_error(
                "isolated carriage returns are not allowed",
                Vec::new(),
                false,
            );
            return;
        } else if is_trivia_space(curr) {
            s.next(&c.input, i);
        } else if curr == '-' {
            let i = c.input.next(i);
            if c.input.get(i) != '-' {
                return;
            }
            s.next(&c.input, i);
            take_until_fn(|ch| ch == '\n', c, s);
        } else if curr == '/' {
            let i = c.input.next(i);
            if c.input.get(i) != '-' {
                return;
            }
            let i = c.input.next(i);
            let curr = c.input.get(i);
            if curr == '-' || curr == '!' {
                // "/--" and "/-!" are documentation comments: tokens, not trivia.
                return;
            }
            // Lean steps over the character after "/-" without looking at it.
            s.next(&c.input, i);
            finish_comment_block(false, 1, c, s);
            if s.has_error() {
                return;
            }
        } else {
            return;
        }
    }
}
