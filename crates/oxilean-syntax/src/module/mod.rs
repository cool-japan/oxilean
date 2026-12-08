//! A file as a module: header, imports, and the environment a file starts with.
//!
//! # What belongs here (track `module`)
//!
//! * The **header**: `Lean.Parser.parseHeader` (the header parser is a root, not a category
//!   member; its tokens are in the token table only while it runs), and the **command parser**
//!   `Lean.Parser.parseCommand` with its recovery between commands (`consumeInput`,
//!   `ModuleParserState.recovering`, `setLeadingStart`, the end-of-input command): the
//!   implementation of [`crate::api::CommandParser`].
//! * The **import graph**: from the imports of a header to the set of modules of the
//!   environment, in **Lean's module order** (the order of `<env>.modules.txt` in the dump), with
//!   visibility by import level (`public`, `meta`, `all`).
//!   The **namespaces** visible in a file are those registered by the modules of the **public**
//!   import closure only (a dependency's non-public imports are not loaded), and those of an
//!   imported module are the ones its `.olean` holds: built with asynchronous elaboration, it
//!   lacks the prefixes only theorems create, which a per-file dump (`Elab.async = false`) does
//!   record. Both measured by the Mathlib dump (`w8b-dump-mathlib.result.json`, item 7b and its
//!   format notes); see [`crate::env`](mod@crate::env) and [`crate::grammar::NamespacesRecord`].
//! * **Module summaries**: for every module the entries it registers (tokens, kinds, categories,
//!   parsers with their scope and `reg_index`, aliases, namespaces, parser constants), compiled
//!   once and shared between files.
//! * **The state after import** (rule **E25a**): the tiers builtin < imported < in-file <
//!   activated by `open … in`; inside the imported tier the modules in import order and the
//!   entries of a module by `reg_index`; scoped entries collected per namespace in the same
//!   order. The result is a [`crate::env::OrderedState`].
//! * The **driver**: the implementation of [`crate::api::ModuleFrontend`] (the loop itself is
//!   [`crate::api::ModuleFrontend::parse_module`]).
//!
//! # Types this track must use
//!
//! * [`crate::api::ModuleParserState`], [`crate::api::CommandOutput`], [`crate::api::Message`]
//!   (positions through [`crate::filemap::FileMap`]), [`crate::api::mk_eoi`],
//!   [`crate::api::is_terminal_command`].
//! * [`crate::parser::InputContext`], [`crate::parser::ParserModuleContext`],
//!   [`crate::parser::run_parser_fn`], [`crate::parser::ParserState`] (its `all_errors` are the
//!   source of the messages of a command).
//! * [`crate::grammar::Record`] and its record types as the input of summaries;
//!   [`crate::env::EntrySpec`], [`crate::env::EntryTier`] for the ordered entries.
//! * [`crate::syntax::Syntax::update_leading`] is **not** applied by the parser; whether a
//!   consumer wants it is the consumer's decision (the gold dump is taken before it).
//!
//! This crate reads no files outside its tests: the text of dump files and of sources is given
//! to it by the caller, so that it also works where there is no file system (`wasm32`).
//!
//! # Implemented (task 2.1)
//!
//! * [`order`]: `HeaderSyntax.imports` and `importModulesCore` (the module order and, per
//!   module, whether its data is loaded: the modules whose namespaces and parser entries a file
//!   sees). Checked against the module orders real Lean printed for corpus files (test
//!   `gold_modorder`, variable `OXILEAN_MODORDER_ROOT`: 45 of 45 equal; 2 of the 47 samples are
//!   left out because Lean's own run printed no order).
//! * [`text`]: `String.crlfToLf`, the text Lean's frontend parses.

pub mod order;
pub mod text;

pub use order::{
    header_imports, import_modules, Import, ImportGraph, ImportLine, ImportedModule, IrPhases,
    ModuleOrder, OLeanLevel,
};
pub use text::crlf_to_lf;
