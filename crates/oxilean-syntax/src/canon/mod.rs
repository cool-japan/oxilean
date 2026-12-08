//! The canonical text of a syntax tree: the form in which trees are compared with real Lean.
//!
//! The gold dump (`OXILEAN_GOLD_ROOT`, see the crate documentation) stores the tree of every
//! command (field `tree`) and of every file header (field `header_tree`) in a bracket form
//! written by the gold producer, `gold-tools-v2/Main.lean`, functions `quoteAtom`, `identText`
//! and `canonGo` (section "Canonical bracket form"). This module has
//!
//! * the **printer** ([`print`](fn@print), [`print_with`]): a port of `canonGo`, byte for byte what the
//!   producer writes for the same tree;
//! * the **reader** ([`read_tree`], [`read_tree_strict`], [`Reader`]): text to
//!   [`Syntax`](crate::syntax::Syntax) with **structured names**: every kind goes through
//!   [`Name::from_display`](crate::name::Name::from_display), every identifier through a port of
//!   Lean's identifier grammar, and the printer writes them back through
//!   [`Name`](crate::name::Name)'s `Display` (Lean's `Name.toString`).
//!
//! # The format
//!
//! ```text
//! tree  := node | null | atom | ident | "<missing>"
//! node  := "(" KIND (" " tree)* ")"        KIND = Name.toString of the kind; "(KIND)" if no children
//! null  := "[" (tree (" " tree)*)? "]"     a node of nullKind; "[]" if empty
//! atom  := '"' (char except \ and "  |  "\\"  |  "\"")* '"'   (newlines stay literal)
//! ident := raw source text, or Name.toString of the value when the raw text is empty
//! ```
//!
//! Each rule and where the producer makes it:
//!
//! | rule | producer (`Main.lean`) | here |
//! |---|---|---|
//! | atom quoting: only `\` → `\\` and `"` → `\"` (not Lean's `String.quote`) | `quoteAtom` | [`print::push_atom`], `read_atom` |
//! | identifier: raw text, or `toString val` if the raw text is empty | `identText` | [`names::ident_text`], [`names::read_ident`] |
//! | null node in brackets, children separated by one space | `canonGo`, `k == nullKind` | [`print_into`], [`Reader`] |
//! | other node: `(`, `toString k`, ` child`…, `)` | `canonGo`, last branch | [`print_into`], [`names::read_kind`] |
//! | `<missing>` | `canonGo`, first case | both |
//! | body elision `(BODY s e)` / `(BY s e)` outside quotations (only in the first dump `gold`) | `canonGo`, `bodyKinds`, `byKinds`, `isQuotKind`, `posStr` | [`PrintOptions`] (printer only) |
//!
//! Headers (`header_tree`) use the same printer (`canon cfg hdr` in `processFile`), and nothing
//! else in the record holds a tree.
//!
//! ## The empty identifier and the null node
//!
//! The identifier in a `hygieneInfo` node has empty raw text (`hygieneInfoFn`,
//! `Lean/Parser/Basic.lean`), so `identText` prints `toString .anonymous` = `[anonymous]`, the
//! same text as a null node holding the identifier `anonymous`. The reader reads `[anonymous]` as
//! the empty identifier exactly when it is a child of a node of kind `hygieneInfo`
//! ([`crate::syntax::kinds::hygiene_info`]). On the pinned gold dump this separates 761,565 empty
//! identifiers from 10 null nodes (measured by `tests/canon_gold.rs`).
//!
//! ## Synthetic atoms and script identifiers
//!
//! Mathlib's sub- and superscript parsers (`Mathlib/Util/Superscript.lean`,
//! `scriptFnNoAntiquot`) parse the mapped text and align the result to the source:
//!
//! * atoms keep the mapped text (`(num "2")` for the source `₂`, 148 commands of the gold
//!   dump). The text cannot show that: they print and read like every other atom (`quoteAtom`).
//!   Telling them apart is the job of the alignment of leaves with the source (token track);
//! * identifiers get the aligned source substring as raw text (`ⁿ`) but keep the value parsed
//!   from the mapped text (`n`). The printer writes the raw text, so the value is lost; the
//!   reader reports these identifiers ([`NameDoubt::NotIdentifierText`]): 3 distinct texts,
//!   149 occurrences, 75 commands of the gold dump. They align with the source by raw text, so
//!   a leaf alignment does not see them either.
//!
//! Positions are not part of the text: every tree read carries
//! [`SourceInfo::None`](crate::syntax::SourceInfo::None).
//!
//! ## Names that the text does not determine
//!
//! `Name.toString` is not injective: a name printed without escaping (macro scopes,
//! inaccessible, pseudo-syntax) or with a component containing `»` prints like a name with a
//! dot inside a component. The reader reports such names ([`NameDoubt`], [`ReadTree::doubts`])
//! instead of guessing; [`read_tree_strict`] refuses them (none among the kinds of the gold
//! dump). An identifier text that is not a complete identifier of Lean's source grammar (the
//! script identifiers above) is reported the same way. The counts on the gold dump are produced
//! by `tests/canon_gold.rs`.
//!
//! # Depth
//!
//! Printer and reader use explicit stacks: the depth of a tree is limited by memory, not by the
//! call stack (which matters for `wasm32`).
#![forbid(unsafe_code)]

pub mod names;
pub mod print;
pub mod read;

#[cfg(test)]
mod tests;

pub use names::{
    display_doubt, ident_text, read_ident, read_kind, IdentReading, KindReading, LeanNames,
    NameDoubt, NameSource,
};
pub use print::{is_quot_kind, print, print_into, print_with, PrintOptions};
pub use read::{
    read_tree, read_tree_strict, CanonError, CanonErrorKind, DoubtfulName, ReadTree, Reader,
};
