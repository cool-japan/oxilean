//! Hand-written parsers: the parts of Lean's and Mathlib's grammar that are code, not data.
//!
//! Most parsers are compiled from descriptions ([`crate::grammar`]). A few are written directly
//! against parser functions in Lean; the dump lists them (`opaque.tsv`, and the `native` leaves
//! of trees) and each needs a port here.
//!
//! # What belongs here (track `native`)
//!
//! * **Documentation comments**: the plain body parser (`commentBody`) and the Verso parsers
//!   (`Lean.Doc.Parser`: `ifVerso`, `ifVersoModuleDocs` and the block and inline grammar behind
//!   them), selected by the options `doc.verso` and `doc.verso.module` of the parser context.
//!   Rules **V1-V43**.
//! * **Interpolated strings** (`interpolatedStr`): rule **E34**.
//! * **Cross-reference identifiers** and the other parser functions of the toolchain that the
//!   dump marks opaque: rule **E38**.
//! * **Superscripts and subscripts** (`Mathlib.Tactic.Superscript.scriptParser`) driven by the
//!   two [`crate::grammar::MappingRecord`]s: rule **E45**.
//! * `Lean.Html.Syntax` (`jsxText`) of ProofWidgets.
//! * The **native function values** of `native` leaves ([`crate::grammar::ExprTree::Native`]):
//!   the predicates of `checkStackTop` (`Lean.Parser.Term.isIdent`,
//!   `Lean.Parser.Term.isIdentOrDotIdentOrProj`), the character predicates of `takeWhile`-like
//!   functions, and the result transformer of `many1Unbox`.
//! * Literal decoding where a parser needs the value of a literal (`decodeNatLitVal?`,
//!   `decodeStrLit`, `decodeQuotedChar`), which [`crate::syntax`] deliberately does not contain.
//!
//! # Types this track must use
//!
//! * [`crate::parser::Parser`], [`crate::parser::ParserFn`], [`crate::parser::ParserContext`],
//!   [`crate::parser::ParserState`]: a native parser is an ordinary parser; it reads the options
//!   from `c.module.options` ([`crate::parser::Options`]) and the input from `c.input`.
//! * [`crate::grammar::ParserAlgebra::apply_native`] is how a native parser is reached from a
//!   tree: the engine algebra dispatches on the constant's name to the functions of this module.
//!   Every `opaque` name and every `native` identifier of the dump must have an entry; a missing
//!   one is an error when the grammar is loaded
//!   ([`crate::grammar::CompileError::UnknownNative`]).
//! * [`crate::grammar::Value`] for the non-parser arguments (strings, names, mappings, native
//!   function identifiers).
//! * [`crate::token`] for reading tokens and whitespace; [`crate::syntax::Syntax`] for results.
//!
//! A native parser is named after the Lean constant it ports and nothing in the engine refers
//! to it except through that name in grammar data.
