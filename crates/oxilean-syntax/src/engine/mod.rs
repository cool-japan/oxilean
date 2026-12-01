//! The parser engine: the port of the primitives of `Lean/Parser/Basic.lean` and of the category
//! machinery of `Lean/Parser/Extension.lean`.
//!
//! # What belongs here (track `engine`)
//!
//! * **The primitives**: every constant that builds a parser from an information and a function
//!   (the 81 rows of `primitives.tsv`): sequence and choice (`andthen`, `orelse`, `atomic`,
//!   `lookahead`, `notFollowedBy`), repetition (`many`, `many1`, `sepBy`, `sepBy1`, `optional`),
//!   nodes (`node`, `trailingNode`, `leadingNode`, `group`), the checks (`checkPrec`,
//!   `checkLhsPrec`, `setLhsPrec`, `checkColGe`, `checkColGt`, `checkColEq`, `checkLineEq`,
//!   `checkStackTop`, `checkTailWs`, …), the context changers (`withPosition`,
//!   `withoutPosition`, `withForbidden`, `withoutForbidden`, `incQuotDepth`, `decQuotDepth`,
//!   `suppressInsideQuot`, `withCache`, `withResetCache`), errors and recovery (`errorAtSavedPos`,
//!   `setExpected`, `recover`), and the symbol parsers on top of the token reader.
//! * **Categories**: `categoryParser`, the first-token index and the identifier behaviours
//!   (`indexed`, `peekToken`), `leadingParser`, `trailingLoop`, `prattParser`, **longest match**
//!   with priorities and `choice` nodes (`longestMatchFn`, `runLongestMatchParser`), and the
//!   order of candidates.
//! * **Antiquotations and quotations**: `mkAntiquot`, `withAntiquot`, `tokenWithAntiquot`,
//!   splices and suffix splices, `parserOfStack`, `evalInsideQuot`.
//! * **Environment-dependent parsers**: `withOpen`, `withOpenDecl`, `withSetOption` (they change
//!   the uncacheable part of the context).
//! * The **engine algebra**: the implementation of [`crate::grammar::ParserAlgebra`] with
//!   `Parser =` [`crate::parser::Parser`], which pairs each native name's function with the
//!   information computed by the information algebra.
//!
//! Rules of the engine study implemented here: **E0-E47**, except what the tracks `token`
//! (E0-E5, E18) and `native` (E34, E38, E45) implement.
//!
//! # Types this track must use
//!
//! * [`crate::parser::Parser`] with [`crate::parser::ParserInfo`]: **each primitive is built in
//!   one place**, as one function returning a `Parser`; its information comes from the helpers
//!   of [`crate::parser::ParserInfo`] (`andthen`, `orelse`, `node`, `optional`, …).
//! * [`crate::parser::ParserFn`], [`crate::parser::ParserContext`] (read-only; changed through
//!   [`crate::parser::adapt_cacheable_context_fn`] and
//!   [`crate::parser::adapt_uncacheable_context_fn`] only) and [`crate::parser::ParserState`]
//!   with its methods (`mk_node`, `mk_trailing_node`, the `mk_…error…` family, `restore`,
//!   `merge_errors`).
//! * [`crate::parser::with_cache_fn`] for the parser cache (rule E26).
//! * [`crate::parser::ParserEnv`] for **every** access to the environment: categories and their
//!   tables ([`crate::parser::ParserCategory`], lists newest first), parser constants, aliases,
//!   namespaces, activation of scoped entries. The engine never sees how the environment is
//!   stored.
//! * [`crate::syntax::Syntax`] and [`crate::syntax::SyntaxStack`]; the antiquotation predicates
//!   of [`crate::syntax::Syntax`].
//!
//! # Points of Lean's behaviour that are easy to lose
//!
//! * The state carries over between the candidates of a longest match: the token cache and the
//!   recovered errors are those the previous candidate left (review-modes F2).
//! * The token table is a value of the context. `open … in` replaces it together with the
//!   environment view; the token cache is not reset by that.
//! * Errors of alternatives merge by [`crate::parser::ParserState::merge_errors`]; the order of
//!   merging is visible in messages.
//! * A parser that fails leaves at least one syntax on the stack (`missing`).
