//! **Parser-typed definitions of a file, the parser attributes and `register_parser_alias`**
//! (task 4.5).
//!
//! Lean registers parsers that are written as Lean code, not as `syntax`:
//!
//! ```text
//! @[term_parser] def piNotation := leading_parser:leadPrec unicodeSymbol "Π" "PiType" >> …
//! initialize register_parser_alias superscript
//! ```
//!
//! This crate never runs Lean code (plan, decision D4). A definition of type `Parser` or
//! `TrailingParser` (or a function into them) built from combinators is **evaluated from its
//! source term** to the record the grammar dump writes for it (`GD.Walk.classify` and `walk`):
//! the walked expression ([`crate::grammar::ExprTree`]) for a combinator definition, `opaque` with
//! the reason for one that reaches the level of parser functions. The one compiler of the crate
//! then evaluates it like a dumped constant (a layer of the file on top of the toolchain and
//! Mathlib layers).
//!
//! * [`sig`]: what the evaluator knows about the constants a definition names (signatures with
//!   their defaults, scalar values, character mappings), layered: toolchain
//!   (`data/core.signatures.jsonl`), the file's own constants, other modules.
//! * [`elab`]: the evaluator, from a term to the walked expression (`touchesFn` and `walk`).
//! * [`accept`]: every value position of the evaluator shown accepted by Lean's elaborator,
//!   else a named gap (step S4r: why a definition with an elaboration error decides nothing).
//! * [`decl`]: the handler of `Lean.Parser.Command.declaration` (`def`, `abbrev`, `instance`):
//!   which declarations are parser-typed (with or without a type ascription), their full names,
//!   parameters and records; scalar definitions.
//! * `descr_val` (crate-internal): the value of a `ParserDescr` definition written as
//!   constructor applications with literal arguments (`def pd : ParserDescr := .node `k 1024 …`).
//! * [`attr`]: the parser attributes (`elabAttr`, `ParserAttribute.add`), each under its own
//!   error handler as in Lean.
//! * [`ty`]: the types the evaluator needs (written type terms; the rule that recognises a
//!   parser-typed definition without a type ascription).
//! * [`alias`]: `initialize register_parser_alias …` (a module effect for importers).
//! * [`decl_alias`]: Batteries' `alias name := target` of a description constant (step S4b).
//! * [`vars`]: whether the scope has section variables (`withCache` of `leading_parser`).

pub mod accept;
pub mod alias;
pub mod attr;
pub mod decl;
pub mod decl_alias;
pub(crate) mod descr_val;
pub mod elab;
pub mod funbind;
pub mod sig;
pub mod ty;
pub mod vars;

pub use elab::{app_node, top_node, tree_deps, visit_expr, Elab, LocalParam, LocalRef};
pub use sig::{
    core_const_info, core_signatures, read_signatures, sig_of_def_record, ConstInfo, FileConsts,
};
