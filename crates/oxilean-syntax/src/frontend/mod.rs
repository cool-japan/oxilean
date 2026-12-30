//! **Mode N: reading a `.lean` file from its text alone** (wave W11, phase 5).
//!
//! Mode G (the instrument of [`crate::env`] and the tests under `tests/gold/`) takes the state
//! before each command from the gold dump. This module computes it from the source: the imports
//! of the header, the modules they load, and the commands of the file one after the other.
//!
//! # Implemented (step S1, task 5.0 part 1: the state after the header for toolchain imports)
//!
//! * [`imports`]: the header read as `HeaderSyntax.isModule` / `HeaderSyntax.imports` read it
//!   (`Lean/Elab/Import.lean:26-41`), and the import edges of every toolchain module
//!   (`data/core.imports.jsonl`, dumped by `grammardump imports`).
//! * [`decls`]: the toolchain's declarations as shipped data (`data/core.decls.txt`, a
//!   front-coded form of the dump's `core.declnames.tsv` and `core.exports.jsonl`).
//! * [`toolchain`]: the shipped data grouped by module ([`toolchain::Toolchain`]).
//! * [`header`]: the state after a header ([`header::HeaderState::build`]), the rules of
//!   `processHeaderCore`, `importModulesCore` and `ParserExtension.mkInitial`; checked against real
//!   Lean on header probes written for it (`tests/frontend_header_lean.rs`) and against the gold
//!   dump on its toolchain-only files (`tests/frontend_header_gold.rs`, ignored).
//!
//! # Implemented (step S2, task 5.0 part 2 and the core of 5.1: the driver)
//!
//! * [`driver`]: [`Frontend::parse_file`] reads a file whose imports are toolchain modules from
//!   its text alone, command by command (`Lean/Elab/Frontend.lean:64-82`,
//!   `Lean/Language/Lean.lean:593-601`): every command parsed in the state the commands before
//!   it left, its effect applied by the context tracker (scopes, options, namespaces, `open`)
//!   and the command handlers (the file's `syntax`, `notation`, `macro`, `declare_syntax_cat`,
//!   parser attributes; global, scoped and local) to the parser extension's state stack
//!   ([`crate::env::stack::ParserStateStack`]). [`Frontend::command`] resumes from any kept
//!   snapshot; [`Frontend`] is the crate's [`crate::api::ModuleFrontend`].
//! * [`state`]: the snapshot [`FrontendState`] and the named reasons ([`StateGapCause`]) why
//!   the state after a command may not be Lean's; the driver never stops early and carries the
//!   first such reason to the end of the file.
//! * Checked against real Lean on 46 toolchain-only files written for the purpose
//!   (`tests/frontend_files_lean.rs`, gate G-N0): 46 headers identical, and of the 1,357
//!   commands 1,314 parsed in a known state and identical in tree, parse messages, end position
//!   and range, none different (until S2b's entry 6, `w9c_c06_pdef` #25 differed: an in-file
//!   `ParserDescr` term is evaluated now when it is constructor applications with literal
//!   arguments) and 43 after a command the file defines
//!   itself that the driver cannot follow (carried under a named cause; at the end of S2 it was
//!   1,275 identical, none different and 82 carried, before step S2b). On the 152 gold files
//!   whose imports are toolchain modules (`tests/frontend_files_gold.rs`, ignored): all 2,178
//!   commands identical, with their ranges and the state each was parsed in, 8 of them under 2
//!   named gaps.
//!
//! ```
//! use oxilean_syntax::canon::print;
//! use oxilean_syntax::frontend::{FileConfig, Frontend};
//!
//! let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
//! let text = "notation:65 a \" <+-+> \" b => a + b\ndef x := 1 <+-+> 2\n";
//! let out = frontend.parse_file(text, &FileConfig::plain("Example.lean"));
//! // `notation`, `def`, the end of the input.
//! assert_eq!(out.commands.len(), 3);
//! for command in &out.commands {
//!     assert!(command.output.messages.is_empty() && command.after.unknown.is_none());
//! }
//! // The second command is read with the notation of the first in force.
//! let tree = print(&out.commands[1].output.syntax);
//! assert!(tree.contains("\"<+-+>\""), "{tree}");
//! ```
//!
//! # Implemented (step S2b: file-defined commands and the module system)
//!
//! * The command macros a file defines with `macro` and a quotation are expanded as Lean expands
//!   them ([`crate::command::cmd_macro`]); the file's own `macro_rules`, `elab_rules` and
//!   elaborator attributes for imported command kinds are followed or named as gaps, and a
//!   command kind without any macro or elaborator gets Lean's error with a known state.
//! * The visibility rules of `module` files: a command Lean elaborates with exporting on (a
//!   non-local `syntax`, and `macro`, `notation` and the other commands that expand into one)
//!   resolves parser constants and categories in the public part of the environment (the
//!   crate-private `exporting` module): those of a module imported without `public` are
//!   hidden, as in Lean ("unknown category `c`, must be imported publicly"; checked against
//!   real Lean on the four `module` fixtures `s2b_m01` to `s2b_m04`).
//! * Equal to real Lean on 10 fixtures written for the step (`tests/frontend_files_lean.rs`): 10
//!   headers and 157 commands, 153 of them in a known state, all identical, and 4 carried.
//!
//! # Implemented (step S4)
//!
//! * [`export`]: [`summary::ModuleSummary::of_run`], a module's summary from the driver's run
//!   over its own file (global and scoped entries, never local ones; parser-typed constants
//!   with their `meta` mark; aliases with whether their `initialize` is `meta`; namespaces,
//!   declarations, `export` aliases; `Partial` at the first command not known).
//! * [`alias`]: the initializer rule of `runInitAttrForMod` for parser aliases of summaries;
//!   two initializers that both run and register one name fail the import as in Lean. The
//!   driver refuses a summary constant that is not marked `meta` from a module imported for
//!   run time, and stops after a header whose imports failed (Lean processes no command then).
//! * Equal to real Lean on 26 importers of 11 declaring modules (`tests/frontend_alias_lean.rs`:
//!   header failure, every tree, the rule messages).
//!
//! # Implemented (step S4b)
//!
//! * A summary made from source lists the constants a command declares (private ones
//!   included), so a generated kind name skips the names of the imports as `mkUnusedBaseName`
//!   does (`Lean/Elab/Util.lean:197-241`; `tests/frontend_unused_name_lean.rs`, 17 importers).
//! * Character mapping definitions of a file (`mkMapping` of two string literals) are
//!   evaluated and recorded in the summary (`tests/frontend_mapping_lean.rs`).
//! * A file whose import closure holds a `Partial` summary gets the named gap
//!   [`StateGapCause::ImportedSummaryPartial`] (the nearest such module, with its root cause).
//! * Command macros whose antiquotations are Lean terms of a closed set (pattern variables,
//!   `x.getId`, literals, `++`, `mkIdent`, `quote`, application, `$`, `<|`, parentheses) are
//!   expanded, their identifiers resolved in the scope of the `macro` command as Lean elaborates
//!   the `macro_rules` there (an identifier the port cannot resolve: syntax without rule and
//!   Lean's message, which is Lean's answer only when the constant does not exist; the port's
//!   set of declarations lacks generated ones, finding B1 of the S4b review); the
//!   hygienic names are Lean's (`withInitQuotContext`: the context
//!   `<module>.<hash of the command text>._hygCtx`; the scope numbers counted as Lean's
//!   `nextMacroScope` advances, nested and under `… in` too, step S4d; module `hygiene`);
//!   `initialize x : T ← …` declares `x` (`tests/frontend_macro_terms_lean.rs`, 13 files).
//! * Elaborator attributes written inside a syntax quotation are data, not rules of the
//!   command; a measured list of command kinds without parser effect
//!   ([`Frontend::with_measured_no_effect`], corpus-side data) keeps the state known after a
//!   command the file elaborates with its own `elab`.
//! * Batteries' `alias name := target` of a `ParserDescr` / `TrailingParserDescr` constant
//!   declares a description constant of the same type referring to the target, in the file and
//!   in its summary ([`crate::command::pdef::decl_alias`];
//!   `tests/frontend_batteries_alias_lean.rs`).
//! * Imported parser registrations and constants whose compilation reaches an alias that
//!   differs in the file are compiled with the file's alias table, and fail at their use with
//!   Lean's "failed to load parser …" when it lacks the alias (`mkLazyImportedParser`,
//!   `Lean/Parser/Extension.lean:370-397`; module `imported`;
//!   `tests/frontend_alias_table_lean.rs`).
//!
//! # Not here
//!
//! The complete list is in `README.md` ("Not done"). Not done: the `meta` check of parser
//! constants read from summaries that do not carry the mark (made from the grammar dump; the
//! toolchain's is [`meta_marks`], summaries made from source carry it);
//! command macros whose right-hand side is Lean code or whose antiquotations are terms outside
//! the closed set, `notation` / mixfix commands of the
//! command category, `elab` / `elab_rules` / `macro_rules` of the file (named gaps),
//! the namespace export rule of summaries (S5), the language server's import level `server`
//! (only the option `Elab.inServer`, which the initializer rule of aliases reads, is), and the
//! data of the 37 toolchain modules outside `import Lean, Lake` (their edges are shipped; their
//! parsers, constants, namespaces and declarations are not: such a module loads no data, and the
//! driver marks the file's state as not known).

pub mod alias;
mod attr_place;
pub mod cache;
mod classes;
mod cmdkinds;
mod decisions;
pub mod decls;
pub mod driver;
pub mod export;
mod exporting;
pub mod header;
mod hygiene;
mod imported;
pub mod imports;
pub mod initializers;
pub(crate) mod instances;
pub mod layered;
pub mod meta_marks;
pub mod plain;
mod ported;
mod rules;
pub mod state;
pub mod summary;
mod text_eval;
pub mod toolchain;
mod toolchain_macros;
mod usercode;

#[cfg(feature = "instrument-faults")]
pub use driver::FrontendFault;
pub use driver::{CommandStep, FileOutput, Frontend, HeaderStep};
pub use state::{
    AssumedUserCode, CommandStatus, FileConfig, FrontendState, StateGap, StateGapCause,
};

use std::fmt;

/// Why the shipped data or the toolchain's parsers could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendError {
    /// A shipped file does not read.
    Data(String),
    /// The header parser or a registration does not compile.
    Engine(String),
}

impl fmt::Display for FrontendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrontendError::Data(e) => write!(f, "shipped data: {e}"),
            FrontendError::Engine(e) => write!(f, "engine: {e}"),
        }
    }
}

impl std::error::Error for FrontendError {}
