//! Tactic syntax: the tactic blocks of `by` (module [`block`], parsed by the term parser with
//! Lean's layout rules), and [`TacticParser`], which runs that parser over a token slice and
//! returns the semantic view [`TacticExpr`] (module [`view`]).

pub mod block;
pub(crate) mod faults;
pub mod functions;
pub(crate) mod names;
pub mod tacticparser_type;
pub mod types;
pub mod view;

// Re-export all types
pub use block::{
    AltRhs, ByteRange, SeqKind, TacticAlt, TacticArg, TacticBlock, TacticCall, TacticKind,
    TacticNode, TacticSeq, WrittenTactic,
};
pub use tacticparser_type::*;
pub use types::*;
