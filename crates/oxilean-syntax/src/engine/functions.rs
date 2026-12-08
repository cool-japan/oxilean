//! **The function values of `native` leaves** ([`crate::grammar::NATIVE_FUNCTIONS`]): each id
//! of the dump with its Rust function, ported from the Lean value the table quotes.
//!
//! The kinds are those of the Lean types: `Syntax → Bool` ([`SyntaxPredicate`]),
//! `Syntax → Syntax` ([`SyntaxMap`]) and `Char → Bool` ([`CharPredicate`]). A
//! [`Value::NativeClosure`] carries the values of the parameters the function closes over
//! (`Lake.Toml.numeralOfKind#0` closes over `kind`).

use super::recovery::CharPredicate;
use super::sequence::{many1_unbox, SyntaxMap, SyntaxPredicate};
use crate::grammar::{CompileError, Value};
use crate::name::Name;
use crate::syntax::Syntax;
use crate::token::classes::is_whitespace;
use std::sync::Arc;

/// Every id this module has a function for (equal to the ids of
/// [`crate::grammar::NATIVE_FUNCTIONS`]; a unit test checks it).
pub const FUNCTION_IDS: &[&str] = &[
    "Lean.Parser.Term.isIdent",
    "Lean.Parser.Term.isIdentOrDotIdentOrProj",
    "Lean.Parser.many1Unbox#0",
    "Lean.Parser.Command.declId#0",
    "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWsOrDelim#0",
    "Char.isWhitespace",
    "Char.isAlpha",
    "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.tagName.isTagNameChar",
    "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.attrName.isAttrNameFirstChar",
    "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.attrName.isAttrNameChar",
    "Lake.Toml.numeralOfKind#0",
];

/// Whether the engine has the function `id`.
pub fn has_function(id: &str) -> bool {
    FUNCTION_IDS.contains(&id)
}

/// `Lean.Parser.Term.isIdent`: an antiquotation or an identifier.
fn is_ident(stx: &Syntax) -> bool {
    stx.is_antiquot() || stx.is_ident()
}

/// `Lean.Parser.Term.isIdentOrDotIdentOrProj`.
fn is_ident_or_dot_ident_or_proj(stx: &Syntax) -> bool {
    is_ident(stx)
        || stx.is_of_kind(&Name::dotted("Lean.Parser.Term.dotIdent"))
        || stx.is_of_kind(&Name::dotted("Lean.Parser.Term.proj"))
}

/// `Char.isAlpha`: an ASCII letter.
fn is_alpha(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// `Lean.Html.isControl` (`Lean/Data/Html/Spec.lean`).
fn html_is_control(c: char) -> bool {
    let n = u32::from(c);
    n <= 0x1F || (0x7F..=0x9F).contains(&n)
}

/// `Lean.Html.isAsciiWhitespace`.
fn html_is_ascii_whitespace(c: char) -> bool {
    matches!(u32::from(c), 0x09 | 0x0A | 0x0C | 0x0D | 0x20)
}

/// `Lean.Html.isNonCharacter`.
fn html_is_non_character(c: char) -> bool {
    let n = u32::from(c);
    (0xFDD0..=0xFDEF).contains(&n) || (n & 0xFFFE == 0xFFFE && n <= 0x10FFFF)
}

/// `isAttrNameChar`.
fn is_attr_name_char(c: char) -> bool {
    !html_is_control(c)
        && !matches!(c, ' ' | '"' | '\'' | '>' | '/' | '=')
        && !html_is_non_character(c)
}

fn unknown<P>(value: &Value<P>, what: &str) -> CompileError {
    CompileError::UnknownNative(format!("{} as {what}", value.kind_name()))
}

/// The id (and closure values) of a function-valued argument.
fn native_id<P>(value: &Value<P>) -> Option<(&str, &[Value<P>])> {
    match value {
        Value::NativeFn(id) => Some((id, &[])),
        Value::NativeClosure(id, values) => Some((id, values)),
        _ => None,
    }
}

/// The `Syntax → Bool` function a value denotes.
pub fn syntax_predicate<P>(value: &Value<P>) -> Result<SyntaxPredicate, CompileError> {
    let Some((id, values)) = native_id(value) else {
        return Err(unknown(value, "Syntax → Bool"));
    };
    Ok(match id {
        "Lean.Parser.Term.isIdent" => Arc::new(is_ident),
        "Lean.Parser.Term.isIdentOrDotIdentOrProj" => Arc::new(is_ident_or_dot_ident_or_proj),
        "Lake.Toml.numeralOfKind#0" => {
            let kind = match values.first() {
                Some(Value::Name(kind)) => kind.clone(),
                _ => return Err(CompileError::Unbound(format!("parameter kind of {id}"))),
            };
            Arc::new(move |stx: &Syntax| stx.is_of_kind(&kind))
        }
        other => return Err(CompileError::UnknownNative(other.to_owned())),
    })
}

/// The `Syntax → Syntax` function a value denotes.
pub fn syntax_map<P>(value: &Value<P>) -> Result<SyntaxMap, CompileError> {
    match native_id(value) {
        Some(("Lean.Parser.many1Unbox#0", _)) => Ok(Arc::new(many1_unbox)),
        Some((other, _)) => Err(CompileError::UnknownNative(other.to_owned())),
        None => Err(unknown(value, "Syntax → Syntax")),
    }
}

/// The `Char → Bool` function a value denotes.
pub fn char_predicate<P>(value: &Value<P>) -> Result<CharPredicate, CompileError> {
    let Some((id, _)) = native_id(value) else {
        return Err(unknown(value, "Char → Bool"));
    };
    Ok(match id {
        "Lean.Parser.Command.declId#0" => {
            Arc::new(|c: char| is_whitespace(c) || c == ',' || c == '}')
        }
        "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWsOrDelim#0" => {
            Arc::new(|c: char| is_whitespace(c) || matches!(c, '(' | ')' | ':' | '{' | '}' | '|'))
        }
        "Char.isWhitespace" => Arc::new(is_whitespace),
        "Char.isAlpha" => Arc::new(is_alpha),
        "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.tagName.isTagNameChar" => {
            Arc::new(|c: char| !html_is_ascii_whitespace(c) && c != '\0' && c != '/' && c != '>')
        }
        "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.attrName.isAttrNameFirstChar" => {
            Arc::new(|c: char| is_attr_name_char(c) && c != '{')
        }
        "_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.attrName.isAttrNameChar" => {
            Arc::new(is_attr_name_char)
        }
        other => return Err(CompileError::UnknownNative(other.to_owned())),
    })
}
