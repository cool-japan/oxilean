//! The six cross-reference identifier parsers of Mathlib (`Mathlib/Tactic/CrossRefAttribute.lean`,
//! `namespace Mathlib.CrossRef`, lines 186-398 at Mathlib `a855d08be9`): `stacksTagFn`,
//! `wikidataIdFn`, `lmfdbIdFn`, `pibaseIdFn`, `dlmfIdFn` and `oeisIdFn`, each ported as Lean wrote
//! it. All six have the same shape: read a run of characters with `takeWhileFn`, fail with
//! `mkError` when the run is empty, check the text of the run, fail with `mkUnexpectedError`
//! (at the end of the run) when it is not an identifier, and otherwise push the literal with
//! `mkNodeToken kind i true` (trailing whitespace included).
//!
//! The `Parser` wrappers (`<x>Parser = withAntiquot (mkAntiquot "<x>" <x>Kind) <x>NoAntiquot`)
//! are grammar data, not ported here (decision N4.1).
//!
//! Lean's character predicates used here (`Char.isAlphanum`, `isDigit`, `isUpper`, `isLower`)
//! are ASCII-only.
//!
//! Planted faults (gate G-ORC, decision N7; the ids are the `*_ONE_MORE` constants of the family
//! module): each function can be made to accept one more character after its run.

use super::{
    DLMF_ID_ONE_MORE, LMFDB_ID_ONE_MORE, OEIS_ID_ONE_MORE, PIBASE_ID_ONE_MORE, STACKS_TAG_ONE_MORE,
    WIKIDATA_ID_ONE_MORE,
};
use crate::native::faults;
use crate::parser::{ParserContext, ParserFn, ParserState};
use crate::syntax::SyntaxNodeKind;
use crate::token::basic::take_while_fn;
use crate::token::literal::mk_node_token;
use std::sync::Arc;

/// `Char.isDigit`: `0`-`9`.
fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// `Char.isUpper`: `A`-`Z`.
fn is_upper(c: char) -> bool {
    c.is_ascii_uppercase()
}

/// `Char.isLower`: `a`-`z`.
fn is_lower(c: char) -> bool {
    c.is_ascii_lowercase()
}

/// `Char.isAlphanum`: an ASCII letter or digit.
fn is_alphanum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// The planted fault of G-ORC: after the run, the function accepts one more character (the
/// character after the run, when there is one). Without the fault (always, outside the unit
/// tests and `instrument-faults`) it does nothing.
fn one_more_character(fault: &'static str, c: &ParserContext, s: &mut ParserState) {
    if faults::active(super::FAMILY_NAME, fault) && !c.input.at_end(s.pos) {
        let i = s.pos;
        s.next(&c.input, i);
    }
}

/// `stacksTagFn` (`CrossRefAttribute.lean:186-201`): four digits or uppercase letters.
pub fn stacks_tag_fn(kind: &SyntaxNodeKind, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    take_while_fn(is_alphanum, c, s);
    one_more_character(STACKS_TAG_ONE_MORE, c, s);
    if s.has_error() {
        return;
    }
    if s.pos == i {
        s.mk_error("stacks tag");
        return;
    }
    let tag = c.input.extract(i, s.pos);
    if !tag.chars().all(|ch| is_digit(ch) || is_upper(ch)) {
        s.mk_unexpected_error(
            "Stacks tags must consist only of digits and uppercase letters.",
            Vec::new(),
            true,
        );
    } else if tag.chars().count() != 4 {
        s.mk_unexpected_error("Stacks tags must be exactly 4 characters", Vec::new(), true);
    } else {
        mk_node_token(kind, i, true, c, s);
    }
}

/// `wikidataIdFn` (`CrossRefAttribute.lean:219-237`): the letter `Q` followed by digits.
pub fn wikidata_id_fn(kind: &SyntaxNodeKind, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    take_while_fn(is_alphanum, c, s);
    one_more_character(WIKIDATA_ID_ONE_MORE, c, s);
    if s.has_error() {
        return;
    }
    if s.pos == i {
        s.mk_error("wikidata id");
        return;
    }
    let id: Vec<char> = c.input.extract(i, s.pos).chars().collect();
    match id.split_first() {
        Some(('Q', rest)) if !rest.is_empty() => {
            if rest.iter().all(|&ch| is_digit(ch)) {
                mk_node_token(kind, i, true, c, s);
            } else {
                s.mk_unexpected_error(
                    "Wikidata ids must consist of the letter Q followed by digits.",
                    Vec::new(),
                    true,
                );
            }
        }
        _ => s.mk_unexpected_error(
            "Wikidata ids must start with the letter Q followed by one or more digits.",
            Vec::new(),
            true,
        ),
    }
}

/// `lmfdbIdFn` (`CrossRefAttribute.lean:257-270`): lower case words with `.` in between; the
/// words can also contain underscores and digits.
pub fn lmfdb_id_fn(kind: &SyntaxNodeKind, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    take_while_fn(|ch| is_alphanum(ch) || ch == '.' || ch == '_', c, s);
    one_more_character(LMFDB_ID_ONE_MORE, c, s);
    if s.has_error() {
        return;
    }
    if s.pos == i {
        s.mk_error("lmfdb id");
        return;
    }
    if !c
        .input
        .extract(i, s.pos)
        .chars()
        .all(|ch| is_lower(ch) || is_digit(ch) || ch == '.' || ch == '_')
    {
        s.mk_unexpected_error(
            "LMFDB ids must consist only of lowercase letters, digits, periods, and underscores.",
            Vec::new(),
            true,
        );
    } else {
        mk_node_token(kind, i, true, c, s);
    }
}

/// `pibaseIdFn` (`CrossRefAttribute.lean:290-313`): one of `P`, `S`, `T` followed by exactly six
/// digits.
pub fn pibase_id_fn(kind: &SyntaxNodeKind, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    take_while_fn(is_alphanum, c, s);
    one_more_character(PIBASE_ID_ONE_MORE, c, s);
    if s.has_error() {
        return;
    }
    if s.pos == i {
        s.mk_error("π-Base id");
        return;
    }
    let id: Vec<char> = c.input.extract(i, s.pos).chars().collect();
    match id.split_first() {
        Some((&first, rest)) => {
            if first != 'P' && first != 'S' && first != 'T' {
                s.mk_unexpected_error("π-Base ids must start with P, S, or T.", Vec::new(), true);
            } else if rest.len() != 6 {
                s.mk_unexpected_error(
                    "π-Base ids must have exactly six digits after P/S/T.",
                    Vec::new(),
                    true,
                );
            } else if !rest.iter().all(|&ch| is_digit(ch)) {
                s.mk_unexpected_error(
                    "π-Base ids must consist of P, S, or T followed by six digits.",
                    Vec::new(),
                    true,
                );
            } else {
                mk_node_token(kind, i, true, c, s);
            }
        }
        None => s.mk_unexpected_error(
            "π-Base ids must consist of P, S, or T followed by six digits.",
            Vec::new(),
            true,
        ),
    }
}

/// `dlmfIdFn` (`CrossRefAttribute.lean:339-353`): DLMF references: lowercase roman numerals,
/// the letters `E`, `F`, `T`, digits, periods and underscores. The error message is one string:
/// the `\` line continuation of `:350-351` drops the line break and the blanks after it.
pub fn dlmf_id_fn(kind: &SyntaxNodeKind, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    take_while_fn(|ch| is_alphanum(ch) || ch == '.' || ch == '_', c, s);
    one_more_character(DLMF_ID_ONE_MORE, c, s);
    if s.has_error() {
        return;
    }
    if s.pos == i {
        s.mk_error("dlmf id");
        return;
    }
    const ALLOWED: [char; 12] = ['i', 'v', 'x', 'l', 'c', 'd', 'm', 'E', 'F', 'T', '.', '_'];
    if !c
        .input
        .extract(i, s.pos)
        .chars()
        .all(|ch| ALLOWED.contains(&ch) || is_digit(ch))
    {
        s.mk_unexpected_error(
            "DLMF references must consist only of (lowercase) roman numerals, the letters E/T/F, digits, periods, and underscores.",
            Vec::new(),
            true,
        );
    } else {
        mk_node_token(kind, i, true, c, s);
    }
}

/// The private `isOeisId` (`CrossRefAttribute.lean:368-372`): `A` followed by exactly six
/// digits.
fn is_oeis_id(id: &[char]) -> bool {
    match id.split_first() {
        Some(('A', rest)) => rest.len() == 6 && rest.iter().all(|&ch| is_digit(ch)),
        _ => false,
    }
}

/// `oeisIdFn` (`CrossRefAttribute.lean:377-388`): the letter `A` followed by six digits.
pub fn oeis_id_fn(kind: &SyntaxNodeKind, c: &ParserContext, s: &mut ParserState) {
    let i = s.pos;
    take_while_fn(is_alphanum, c, s);
    one_more_character(OEIS_ID_ONE_MORE, c, s);
    if s.has_error() {
        return;
    }
    if s.pos == i {
        s.mk_error("oeis id");
        return;
    }
    let id: Vec<char> = c.input.extract(i, s.pos).chars().collect();
    if is_oeis_id(&id) {
        mk_node_token(kind, i, true, c, s);
    } else {
        s.mk_unexpected_error(
            "OEIS ids must be the letter A followed by exactly six digits, e.g. A123456.",
            Vec::new(),
            true,
        );
    }
}

/// The function of a native `<x>NoAntiquot`: `f` over the node kind `kind`.
pub fn parser_fn(
    kind: SyntaxNodeKind,
    f: fn(&SyntaxNodeKind, &ParserContext, &mut ParserState),
) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| f(&kind, c, s))
}
