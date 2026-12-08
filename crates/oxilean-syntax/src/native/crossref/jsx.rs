//! `ProofWidgets.Jsx.jsxText` (`ProofWidgets/Data/Html/Jsx.lean:38-45` at the pinned ProofWidgets):
//!
//! ```text
//! def jsxTextForbidden : String := "{<>}$"
//! def jsxText : Parser :=
//!   withAntiquot (mkAntiquot "jsxText" `ProofWidgets.Jsx.jsxText) {
//!     fn := fun c s =>
//!       let startPos := s.pos
//!       let s := takeWhile1Fn (fun c => !jsxTextForbidden.contains c) "expected JSX text" c s
//!       mkNodeToken `ProofWidgets.Jsx.jsxText startPos true c s }
//! ```
//!
//! This module ports the inner `fn` ([`jsx_text_body_fn`]); `withAntiquot` is applied by
//! [`super::JSX_TEXT_ANTIQUOT`] (`AntiquotUse::function`), whose `mkAntiquot` is the toolchain's
//! own record evaluated by the environment of the run (decision N4.1).
//!
//! Planted fault (gate G-ORC): [`super::JSX_TEXT_ALLOW_DOLLAR`] removes `$` from the forbidden
//! characters.

use super::{FAMILY_NAME, JSX_TEXT_ALLOW_DOLLAR};
use crate::native::faults;
use crate::parser::{ParserContext, ParserState};
use crate::syntax::SyntaxNodeKind;
use crate::token::basic::take_while1_fn;
use crate::token::literal::mk_node_token;

/// `jsxTextForbidden` (`Jsx.lean:38`): the characters that end a JSX text.
const JSX_TEXT_FORBIDDEN: &str = "{<>}$";

/// `fun c => !jsxTextForbidden.contains c` (`Jsx.lean:43`).
fn is_jsx_text_char(ch: char) -> bool {
    let forbidden = if faults::active(FAMILY_NAME, JSX_TEXT_ALLOW_DOLLAR) {
        &JSX_TEXT_FORBIDDEN[..JSX_TEXT_FORBIDDEN.len() - 1]
    } else {
        JSX_TEXT_FORBIDDEN
    };
    !forbidden.contains(ch)
}

/// The `fn` of `jsxText`'s `ParserFn` structure (`Jsx.lean:41-45`): a non-empty run of characters
/// other than `{ < > } $`, as the node token `kind` with its trailing whitespace.
pub fn jsx_text_body_fn(kind: &SyntaxNodeKind, c: &ParserContext, s: &mut ParserState) {
    let start_pos = s.pos;
    take_while1_fn(is_jsx_text_char, "expected JSX text", c, s);
    mk_node_token(kind, start_pos, true, c, s);
}
