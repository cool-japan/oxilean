//! Hand-written parsers: the parts of Lean's and Mathlib's grammar that are code, not data.
//!
//! Most parsers are compiled from descriptions ([`crate::grammar`]). A few are written directly
//! against parser functions in Lean; the dump lists them (`opaque.tsv`, and the `native` leaves
//! of trees) and each needs a port here.
//!
//! # The registry (W10, decision N2)
//!
//! Every native whose function is here is declared once, in the module of its family, as a
//! [`registry::NativeDef`] (specification, Lean source, information, function); the registry
//! collects the eight families ([`registry::FAMILIES`]: [`comment`], [`interp`], [`crossref`],
//! [`script`], [`html`], [`verso`], [`verso_quot`], [`toml`]) and the engine and the information
//! side ask it. A native not ported is [`registry::NativeFunc::NotPorted`] (its named gap at
//! run time); since the W10 merges only the natives of [`toml`] are. Step S0a1 moved [`comment`] in and created the other seven modules empty; S0a2 moved
//! their declarations in from [`crate::grammar::natives`] (and `grammar::natives_toml`, now
//! [`toml`]), with the 22 toolchain constants of type `ParserFn → ParserFn` the engine does not
//! port ([`registry::FnMapDef`]): every native and function map of the seven was `NotPorted` then, and
//! all are ported since their tracks merged (the three function maps and 26 natives of [`toml`]
//! remain).
//!
//! A third kind of declaration (step S0c2) is the **helper** ([`registry::HelperDef`], listed
//! per family in [`registry::Family::helpers`]): a Lean function an oracle case names that is
//! neither a native nor a function map nor a constant of the grammar data (for example a private
//! `ParserFn` of a Verso file, under its mangled name). It has a Lean name, its Lean `file:line`
//! and a builder from [`registry::FnArgs`] to a value. Only the oracle harness's evaluator
//! (`tests/native/harness/expr.rs`) looks helpers up; the compiler, the engine and the
//! information side never reach one (gate G-REG, `registry_helpers_are_closed` of
//! `src/engine/tests.rs`).
//!
//! # The helpers of step 0 (S0b)
//!
//! * [`nested`]: `run_nested` (Lean's `ParserFn.run` on a new input, `scriptFnNoAntiquot`) and
//!   `run_fresh_state` (a fresh state on the same context, Verso's `earlyStopErrorFn`), with the
//!   engine's own fields of the state (depth, gap, recorded standard error) carried in and out
//!   through one function;
//! * [`guard`]: `native_depth_guard`, the depth guard of hand-written recursion (the category
//!   guard's counter and named gap);
//! * [`antiquot`]: an [`registry::AntiquotUse`] applied on both sides (the function from the
//!   toolchain's `mkAntiquot` record, the information only where Lean's contains it);
//! * [`faults`]: the planted faults of the natives (`EngineFault::Native { family, fault }`);
//! * the iterative walks of [`crate::syntax::Syntax`] (`map_infos`, `map_last_info`,
//!   `map_head_info`) for the trees a native rewrites.
//!
//! # What belongs here (track `native`)
//!
//! Written (phase 3b): [`comment`], the plain documentation comments (`commentBody`,
//! `docCommentOpen`) and the three switches between the plain and the Verso body (`ifVerso`,
//! `ifVersoModuleDocs`, `withoutVersoSyntax`); with `doc.verso` set, the Verso body
//! (`Command.versoCommentBody`) was a named gap of step 3e until the W10 track `verso` merged.
//! Written in W10 (the merges of the tracks): [`interp`], the interpolated strings
//! (`interpolatedStrNoAntiquot` and the function map `interpolatedStrFn`,
//! `Lean/Parser/StrInterpolation.lean`), [`crossref`], [`script`], [`html`], [`verso`] and
//! [`verso_quot`]. Everything listed below is written except Lake's TOML grammar ([`toml`]),
//! which compiles to a named gap ([`crate::engine::gaps::not_implemented_fn`]).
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
//! * Since W9 (a `def` record for every parser-typed constant of the toolchain): the
//!   hand-written parsers that no registered parser reaches: the rest of the Verso grammar
//!   (`Lean.Doc.Parser.Block.*`, `Inline.*`, `atomOf`, `charRun`, `onFirstUse`, …),
//!   `Lean.Html.Syntax` (`text`, `comment`, `contentWith`, `parseFirstMany`) and Lake's TOML
//!   grammar (`Lake.Toml.atom`, `chAtom`, `lit`, `epsilon`, `trailing`, `recNode`, …); their
//!   information is in their family modules (written in W9, moved in W10 S0a2), their parser
//!   functions are ported in the family modules except for Lake's TOML grammar.
//! * The **native function values** of `native` leaves ([`crate::grammar::ExprTree::Native`]):
//!   the predicates of `checkStackTop` (`Lean.Parser.Term.isIdent`,
//!   `Lean.Parser.Term.isIdentOrDotIdentOrProj`), the character predicates of `takeWhile`-like
//!   functions, and the result transformer of `many1Unbox`.
//! * Literal decoding where a parser needs the value of a literal: the one port of Lean's
//!   decoders (`decodeNatLitVal?`, `decodeStrLit`, `decodeQuotedChar`, …) is
//!   [`crate::syntax::lit`] (W9 instrument 2, K3); natives call it.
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

pub mod antiquot;
pub mod comment;
pub mod crossref;
pub mod faults;
pub mod guard;
pub mod html;
pub mod interp;
pub mod nested;
pub mod registry;
pub mod script;
pub mod toml;
pub mod verso;
pub mod verso_quot;
