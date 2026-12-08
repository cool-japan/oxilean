//! **The atom and marker parsers of the Verso quotation grammar** (`Lean/DocString/Syntax.lean:
//! 459-502, 543-547`): `atomOf`, `charRun`, `bulletAtom`, `numberAtom` (each `tokenWithAntiquot
//! { fn := rawFn (trailingWs := true) … }`) and `descItemMarker`.
//!
//! Each function names its Lean lines; the control flow, the messages and the positions are
//! Lean's. `tokenWithAntiquot` is the engine's ([`token_with_antiquot_fn`]), `rawFn` the token
//! reader's ([`raw_fn`]).

use super::{fault, FAULT_ATOM_OF_POS, FAULT_BULLET_NO_PLUS, FAULT_CHAR_RUN_ONE};
use super::{FAULT_DESC_NOT_ATOMIC, FAULT_NUMBER_NO_PAREN};
use crate::engine::choice::{atomic_fn, not_followed_by_fn, token_with_antiquot_fn};
use crate::engine::sequence::andthen_fn;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::token::basic::{raw_fn, satisfy_fn, take_while1_fn};
use std::sync::Arc;

/// `atomOf s` (`Syntax.lean:461-470`): the characters of `s`, one `satisfyFn (· == ch)
/// ch.toString` each, chained with `andthenFn` from `fun _ st => st` (so a pending error skips
/// every one of them); on failure `mkErrorAt "'s'" st.pos` (the start), as one raw atom with its
/// trailing whitespace, under `tokenWithAntiquot`.
pub fn atom_of(s: &str) -> ParserFn {
    let mut chars: ParserFn = Arc::new(|_: &ParserContext, _: &mut ParserState| {});
    for ch in s.chars() {
        let msg = ch.to_string();
        let one: ParserFn = Arc::new(move |c: &ParserContext, st: &mut ParserState| {
            satisfy_fn(|d| d == ch, &msg, c, st)
        });
        chars = andthen_fn(chars, one);
    }
    let expected = format!("'{s}'");
    let body: ParserFn = Arc::new(move |c: &ParserContext, st: &mut ParserState| {
        let start = st.pos;
        chars(c, st);
        if st.has_error() {
            // Planted fault (G-ORC): the error at the position where the scan stopped.
            let pos = if fault(FAULT_ATOM_OF_POS) {
                st.pos
            } else {
                start
            };
            st.mk_error_at(&expected, pos, None);
        }
    });
    token_with_antiquot_fn(raw_fn(body, true))
}

/// `charRun ch` (`Syntax.lean:474-479`): `takeWhile1Fn (· == ch) "'ch'"`; on failure
/// `mkErrorAt "one or more 'ch'" st.pos`, as one raw atom with its trailing whitespace, under
/// `tokenWithAntiquot`.
pub fn char_run(ch: char) -> ParserFn {
    let inner_msg = format!("'{ch}'");
    let expected = format!("one or more '{ch}'");
    let body: ParserFn = Arc::new(move |c: &ParserContext, st: &mut ParserState| {
        let start = st.pos;
        if fault(FAULT_CHAR_RUN_ONE) {
            // Planted fault (G-ORC): one character instead of a run.
            satisfy_fn(|d| d == ch, &inner_msg, c, st);
        } else {
            take_while1_fn(|d| d == ch, &inner_msg, c, st);
        }
        if st.has_error() {
            st.mk_error_at(&expected, start, None);
        }
    });
    token_with_antiquot_fn(raw_fn(body, true))
}

/// `bulletAtom` (`Syntax.lean:483-492`): one of `*`, `-`, `+` (`mkEOIError` at the end of the
/// input, `mkErrorAt "'*', '-', or '+'" s.pos` otherwise), as one raw atom with its trailing
/// whitespace, under `tokenWithAntiquot`. The scan does not look at a pending error.
pub fn bullet_atom() -> ParserFn {
    let body: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        if c.input.at_end(s.pos) {
            s.mk_eoi_error(Vec::new());
            return;
        }
        let ch = c.input.get(s.pos);
        let plus = !fault(FAULT_BULLET_NO_PLUS) && ch == '+';
        if ch == '*' || ch == '-' || plus {
            let pos = s.pos;
            s.next(&c.input, pos);
        } else {
            let pos = s.pos;
            s.mk_error_at("'*', '-', or '+'", pos, None);
        }
    });
    token_with_antiquot_fn(raw_fn(body, true))
}

/// `numberAtom` (`Syntax.lean:496-502`): `takeWhile1Fn (·.isDigit) "'0'-'9'" >> satisfyFn (fun c
/// => c == '.' || c == ')') "'.' or ')'"`; on failure `mkErrorAt "a number followed by '.' or
/// ')'" s.pos`, as one raw atom with its trailing whitespace, under `tokenWithAntiquot`.
/// `Char.isDigit` is ASCII `'0'`-`'9'`.
pub fn number_atom() -> ParserFn {
    let body: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
        let start = s.pos;
        take_while1_fn(|d| d.is_ascii_digit(), "'0'-'9'", c, s);
        if !s.has_error() {
            let paren = !fault(FAULT_NUMBER_NO_PAREN);
            satisfy_fn(|d| d == '.' || (paren && d == ')'), "'.' or ')'", c, s);
        }
        if s.has_error() {
            s.mk_error_at("a number followed by '.' or ')'", start, None);
        }
    });
    token_with_antiquot_fn(raw_fn(body, true))
}

/// `descItemMarker` (`Syntax.lean:546-547`): `atomic (atomOf ":" >> notFollowedBy { fn :=
/// satisfyFn (· == ':') "':'" } "':'")`.
pub fn desc_item_marker() -> ParserFn {
    let colon: ParserFn =
        Arc::new(|c: &ParserContext, s: &mut ParserState| satisfy_fn(|d| d == ':', "':'", c, s));
    let seq = andthen_fn(atom_of(":"), not_followed_by_fn(colon, "':'"));
    let atomic = atomic_fn(seq.clone());
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if fault(FAULT_DESC_NOT_ATOMIC) {
            // Planted fault (G-ORC): `atomic` dropped.
            seq(c, s);
        } else {
            atomic(c, s);
        }
    })
}
