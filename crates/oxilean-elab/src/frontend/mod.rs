//! The frontend: one library function that parses, elaborates and kernel-checks a source text,
//! used by every tool that checks a file (`oxilean check`, the build executor, the LSP analysis
//! path, `oxilake check` and the WebAssembly `check`), and by the REPLs (`oxilean repl` and the
//! WebAssembly `repl`) for a term or a declaration typed at the prompt ([`elaborate_term`],
//! [`declare`]).
//!
//! ```
//! use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
//!
//! let (mut env, failures) = environment(EnvSetup::Prelude);
//! assert!(failures.is_empty());
//! let file = elaborate_source("theorem t : True := True.intro", &mut env, &FrontendOptions::default());
//! assert_eq!(file.decls.len(), 1);
//! ```
//!
//! What comes back ([`FileElab`]):
//! - every parsed command ([`DeclElab`]): name, kind, range (characters, UTF-8 bytes and LSP
//!   positions), elaborated type, status, its `by` blocks with per-tactic spans, and its time;
//! - every diagnostic ([`FrontendDiagnostic`]) with a real range: the expression an elaboration
//!   error came from when the elaborator knows it, else the command;
//! - the traced tactic runs of every command's `by` blocks ([`DeclElab::trace`]: every step with
//!   its goals before and after, or its error; see [`crate::tactic::trace`]), the failing steps
//!   as diagnostics at their ranges ([`DiagnosticCause::Tactic`]);
//! - an info tree with one `CommandInfo` root per command at its byte range, and under it one
//!   `TacticInfo` node per tactic step;
//! - the position mapper of the source ([`oxilean_parse::PositionMap`]);
//! - proofs that are not there admitted as Lean admits them ([`crate::admit`]): the declaration
//!   is kernel-checked and added with [`DeclStatus::Admitted`] and its reasons, Lean's warning
//!   for the user's `sorry` ([`DiagnosticCause::UsesSorry`]) and OxiLean's own diagnostic for a
//!   tactic proof without a proof term ([`DiagnosticCause::Unverified`]); the counts per reason
//!   ([`FileElab::admitted_counts`]); and the one rule of the commands that promise
//!   verification ([`FileElab::first_blocker`]).
//!
//! The environment is the caller's: [`environment`] builds one ([`EnvSetup::Prelude`] is the
//! prelude of core types plus the helper lemmas the automation tactics need). The frontend
//! touches no file system, so it also runs on `wasm32`.

mod admitted;
mod commands;
mod compiler;
mod decl_terms;
mod environment;
mod guards;
mod hash_commands;
mod kernel;
mod pipeline;
pub mod prelude;
pub mod prelude_core;
mod recover;
mod scopes;
mod tactics;
mod term;
mod term_tree;
pub(crate) mod timing;
mod types;

#[cfg(test)]
mod admitted_tests;
#[cfg(test)]
mod prelude_tests;
#[cfg(test)]
mod recover_tests;
#[cfg(test)]
mod scopes_tests;
#[cfg(test)]
mod tests;

pub use admitted::{
    AdmittedCounts, CheckBlocker, SorryUse, UnimplementedPart, UnverifiedProof, UNVERIFIED_MESSAGE,
};
pub use decl_terms::{decl_terms, decl_terms_at, DeclTerms, TermsOutcome};
pub use environment::{
    environment, prelude_environment, register_std_helpers, EnvSetup, HelperFailures,
};
pub use kernel::pending_to_declaration;
pub use pipeline::elaborate_source;
pub use tactics::{steps_at_byte, unsupported_steps, TacticDiagnostic};
pub use term::{
    accepted, command_label, declare, diagnostic_sentence, elaborate_term, status_sentence,
    TermResult, TERM_NAME,
};
pub use types::{
    inner_decl, CommandKind, DeclElab, DeclStatus, DiagnosticCause, FileElab, FrontendDiagnostic,
    FrontendOptions, LegacyPipeline, Severity,
};
