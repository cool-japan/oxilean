//! Tokens: the token table, trivia and the token reader (task 1.3; rules E0-E5 and E18 of the
//! engine study).
//!
//! A port of Lean's token reader (`Lean/Parser/Basic.lean`, `Lean/Parser/Types.lean`,
//! `Lean/Data/Trie.lean` of Lean v4.37.0-rc1) on UTF-8 byte offsets. Every function names the Lean
//! function it ports and keeps its behaviour at the edges: which error, at which position, with
//! how many `missing` pushed, and what the token cache holds afterwards. There is no deliberate
//! difference (decision D6). The functions work on [`ParserContext`](crate::parser::ParserContext)
//! and [`ParserState`](crate::parser::ParserState) and leave their result on the syntax stack, as
//! Lean's do: they are the leaves the engine calls.
//!
//! | module | Lean | content |
//! |---|---|---|
//! | [`table`] | `TokenTable`, `Trie` | the persistent trie and its longest match |
//! | [`classes`] | `Char.isWhitespace`, `isQuotableCharDefault`, … | character classes (the identifier classes are in [`crate::name`]) |
//! | [`basic`] | `satisfyFn`, `takeUntilFn`, `takeWhileFn`, `hexDigitFn`, `rawFn`, `chFn`, `strAux` | character-level functions |
//! | [`trivia`] | `whitespace`, `finishCommentBlock` | whitespace and comments |
//! | [`literal`] | `strLitFnAux`, `rawStrLitFnAux`, `charLitFnAux`, `numberFnAux`, `mkNodeToken`, … | literals |
//! | [`ident`] | `identFnAux`, `mkIdResult`, `mkTokenAndFixPos`, `isIdCont`, `nameLitAux` | identifiers against tokens |
//! | [`reader`] | `tokenFnAux`, `tokenFn`, `peekToken`, `rawIdentFn` | the token function and the token cache |
//! | [`leaves`] | `symbolFn`, `nonReservedSymbolFn`, `unicodeSymbolFn`, `identFn`, `identEqFn`, `expectTokenFn`, the literal functions, `fieldIdxFn`, `hexnumFn`, `checkWsBefore`, … | leaf parsers |
//!
//! # Source information
//!
//! Every token the reader builds is an atom, an identifier or a literal node whose atom has
//! `SourceInfo::Original` with an **empty leading** span at the token's start, the token's range,
//! and the whitespace and comments after it as **trailing** span. If reading that whitespace fails
//! (a tab, a carriage return, an unterminated comment), the token is pushed all the same and the
//! error is left in the state. Lean computes the leading whitespace later (`updateLeading`).
//!
//! # The token cache
//!
//! One entry in the state, keyed by the start position only (rule E1). It ignores the forbidden
//! tokens, the token table and the end of the input, as in Lean (decision D6); see [`reader`].
//!
//! # Input
//!
//! The reader sees the text as it is: a carriage return is an error. Lean's frontend converts
//! `\r\n` to `\n` before parsing (`mkInputContext`, `crlfToLf`); that is the business of the code
//! that builds the [`InputContext`](crate::parser::InputContext).
//!
//! # Not here
//!
//! Interpolated strings and the bodies of documentation comments ([`crate::native`]); the
//! antiquotation wrappers (`withAntiquot`, `mkAntiquot`) and `hygieneInfo` ([`crate::engine`]).
//!
//! # Verification
//!
//! `tests/token_lean.rs` replays `tests/fixtures/token_fixture.out`, the output of real Lean on
//! the inputs of `tests/fixtures/token_cases.txt` (the 551 inputs of W6a's lexer oracle and the
//! new groups of this task): token streams with full source information, every leaf function,
//! the token cache scenarios and the character classes. The unit tests plant wrong
//! implementations and require the same replay to fail.

pub mod basic;
pub mod classes;
mod faults;
pub mod ident;
pub mod leaves;
pub mod literal;
pub mod reader;
pub mod table;
pub mod trivia;

#[cfg(test)]
mod tests;

pub use reader::{peek_token, raw_ident_fn, token_fn, PeekError};
pub use table::{Token, TokenTable};
pub use trivia::whitespace;
