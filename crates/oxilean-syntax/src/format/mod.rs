//! **Lean's formatter** (phase 3d): `Std.Format` with its pretty printer, the syntax formatter
//! `Syntax.formatStx`, and the string quoting `String.quote`, ported from the pinned toolchain
//! (Lean v4.37.0-rc1, `Init/Data/Format/Basic.lean`, `Init/Data/Format/Syntax.lean`,
//! `Init/Data/Repr.lean`, `Init/Data/ToString/Extra.lean`).
//!
//! The engine needs it where Lean prints syntax as text: the `out:` line of `dbgTraceState`
//! (`toString` of an `Array Syntax`) and the parser name in the messages of `parserOfStack`
//! (`toString` of the identifier's `Syntax`). Both are `ToString Syntax`, which is
//! `Format.pretty (formatStx stx)` at the default width of 120 columns ([`syntax_to_string`]).
//!
//! | here | Lean |
//! |---|---|
//! | [`Format`], [`FlattenBehavior`], [`Format::pretty`], [`DEF_WIDTH`] | `Std.Format`, `Format.FlattenBehavior`, `Format.pretty` (with `spaceUptoLine`, `merge`, `spaceUptoLine'`, `pushGroup`, `be`, `prettyM`), `Format.defWidth` |
//! | [`format_stx`], [`syntax_to_string`], [`syntax_array_to_string`] | `Syntax.formatStx` (`formatStxAux`), `instance : ToString Syntax`, `instance [ToString α] : ToString (Array α)` with `List.toString` |
//! | [`string_quote`], [`char_quote_core`] | `String.quote`, `Char.quoteCore` (= `repr` of a string) |
//!
//! No reader of the engine formats syntax with source information (`formatStx … (showInfo :=
//! true)`, which prints the leading and trailing text of each token): it is not ported.

pub mod pretty;
pub mod quote;
pub mod syntax;

#[cfg(test)]
mod tests;

pub use pretty::{FlattenBehavior, Format, DEF_WIDTH};
pub use quote::{char_quote_core, string_quote};
pub use syntax::{format_stx, syntax_array_to_string, syntax_to_string};
