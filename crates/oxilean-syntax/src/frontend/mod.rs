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
//!   commands 1,313 parsed in a known state and identical in tree, parse messages, end position
//!   and range, 1 known different (`w9c_c06_pdef` #25, an in-file `ParserDescr` term the handler
//!   of parser-typed definitions does not evaluate) and 43 after a command the file defines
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
//! # Not here
//!
//! The complete list is in `README.md` ("Not done"). Not done: the module visibility of the
//! file's own declarations in a `module` file (`public section`, `public` and `private`
//! modifiers, private by default: the port counts them as public unless their name is a private
//! name, a known silent wrong state) and the `meta` check of parser constants (`getIRPhases`);
//! command macros whose right-hand side is Lean code, `notation` / mixfix commands of the
//! command category, `elab` / `elab_rules` / `macro_rules` of the file (named gaps), the
//! observer's own scopes of a namespaced declaration (`expandNamespacedDeclaration`,
//! `end_local_scope`: the fixture `s2b_c03_namespaced_local` gives Lean's answer without them),
//! module summaries for modules outside the toolchain (S3, S4), the language server's import
//! level `server` (`Elab.inServer`, which only the initializer rule of aliases reads), and the
//! data of the 37 toolchain modules outside `import Lean, Lake` (their edges are shipped; their
//! parsers, constants, namespaces and declarations are not: such a module loads no data, and the
//! driver marks the file's state as not known).

pub mod decls;
pub mod driver;
mod exporting;
pub mod header;
pub mod imports;
mod rules;
pub mod state;
pub mod toolchain;

#[cfg(feature = "instrument-faults")]
pub use driver::FrontendFault;
pub use driver::{CommandStep, FileOutput, Frontend, HeaderStep};
pub use state::{FileConfig, FrontendState, StateGap, StateGapCause};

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
