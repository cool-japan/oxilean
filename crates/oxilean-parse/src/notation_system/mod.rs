//! The notation system: one syntax environment (D1) with Lean's token table,
//! the tables of leading and trailing notations and Lean's scope model; the
//! notation definition (D3); the reader of notation commands (D4); and the
//! core tables, Lean core's own notation commands (D5).
//!
//! The lexer ([`crate::lexer::Lexer::with_env`]) takes the longest match of
//! the environment's token table, and the term parser
//! ([`crate::parser_impl::Parser::with_env`]) is a Pratt parser driven by
//! its notation tables.

pub mod core_table;
pub mod env;
pub mod expand;
pub mod reader;
pub mod types;

#[cfg(test)]
mod tests;

pub use core_table::{core_skipped, LEGACY_HEADS};
pub use env::{OpenDecl, Registered, SyntaxEnv, TokenTable};
pub use expand::{expand_notation, prepare_expansion};
pub use reader::read_command;
pub use types::{
    generated_name, prec, prio, Atom, Expansion, NotationDef, NotationError, NotationItem,
    NotationKind, NotationRef, NotationScope, Origin, ReadCommand, TreeShape,
};
