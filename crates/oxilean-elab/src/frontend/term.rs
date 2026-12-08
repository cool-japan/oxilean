//! One term and one REPL input through the frontend: what the REPLs (`oxilean repl`, the
//! WebAssembly `repl`) elaborate for `#check`, `#eval` and a declaration typed at the prompt,
//! so that they report the frontend's outcome (with the prelude), never a result of their own.
//!
//! - [`elaborate_term`]: the term is elaborated as the body of an auxiliary definition
//!   ([`TERM_NAME`]) in a copy of the environment (the caller's environment is not changed);
//!   the outcome is its value and type, or the frontend's named reason why not.
//! - [`declare`]: the commands of an input, elaborated and added to the environment, each with
//!   its status in words ([`status_sentence`]).
//! - [`diagnostic_sentence`]: a diagnostic as a sentence that names its kind: a construct
//!   OxiLean does not elaborate yet is "not elaborated: …", never the user's error.

use super::pipeline::elaborate_source;
use super::types::{
    DeclElab, DeclStatus, DiagnosticCause, FileElab, FrontendDiagnostic, FrontendOptions,
};
use crate::admit::AdmitReason;
use oxilean_kernel::{Environment, Expr};

/// The name of the auxiliary definition a term is elaborated as.
pub const TERM_NAME: &str = "_oxilean_repl_term";

/// What became of a term.
#[derive(Clone, Debug)]
pub enum TermResult {
    /// Elaborated and accepted by the kernel: its value and type.
    Elaborated {
        /// The elaborated term.
        value: Expr,
        /// Its type.
        ty: Expr,
    },
    /// Not elaborated (or not accepted): the frontend's reason as a sentence
    /// ([`diagnostic_sentence`]).
    NotElaborated(String),
}

/// The options of a REPL input: every check, no tactic trace, no info tree, no clock (so it
/// also runs on `wasm32`).
fn repl_options(add_to_environment: bool) -> FrontendOptions {
    FrontendOptions {
        stop_at_first_error: false,
        kernel_check: true,
        add_to_environment,
        info_tree: false,
        timing: false,
        legacy: None,
        trace_tactics: false,
        module_name: None,
        term_info: false,
    }
}

/// A diagnostic as a sentence naming its kind.
pub fn diagnostic_sentence(diag: &FrontendDiagnostic) -> String {
    // The surface text is final (`crate::verdict::present`).
    diag.message.clone()
}

/// Whether the command was accepted (added to the environment when that was asked for).
pub fn accepted(status: DeclStatus) -> bool {
    matches!(
        status,
        DeclStatus::Checked | DeclStatus::Admitted(_) | DeclStatus::Elaborated
    )
}

/// An admission reason in words.
fn reason_words(reason: AdmitReason) -> &'static str {
    match reason {
        AdmitReason::UserSorry => "sorry",
        AdmitReason::ProofFailed => "a failed proof",
        AdmitReason::UnsupportedTactic => "an unsupported tactic",
        AdmitReason::TacticWithoutTerm => "a tactic proof without a proof term",
        AdmitReason::ElabError => "a term that did not elaborate",
        AdmitReason::Unimplemented => "a part OxiLean cannot build yet",
    }
}

/// The status of command `index` of `file` in words: accepted (and how), or why not, with
/// the frontend's first diagnostic of the command.
pub fn status_sentence(file: &FileElab, index: usize) -> String {
    let Some(decl) = file.decls.get(index) else {
        return "no such command".to_string();
    };
    let first = file
        .diagnostics
        .iter()
        .find(|d| d.decl == Some(index) && !matches!(d.cause, DiagnosticCause::UsesSorry(_)));
    let reason = first.map(diagnostic_sentence);
    // A reason that already opens with the head ("not elaborated: …", from
    // `crate::verdict::present`) is not prefixed again.
    let with = |head: &str| match &reason {
        Some(r) if r.starts_with(head) => r.clone(),
        Some(r) => format!("{head}: {r}"),
        None => head.to_string(),
    };
    match decl.status {
        DeclStatus::Checked => "accepted: checked by the kernel".to_string(),
        DeclStatus::Admitted(reasons) => {
            let names: Vec<&str> = reasons.iter().map(reason_words).collect();
            format!(
                "accepted with admitted parts ({}): not checked in full",
                names.join(", ")
            )
        }
        DeclStatus::Elaborated => "accepted: elaborated (kernel check off)".to_string(),
        DeclStatus::ElabError => with("not accepted"),
        DeclStatus::Unsupported => with("not elaborated"),
        DeclStatus::KernelError => with("not accepted"),
        DeclStatus::NoDeclaration => "applied (a command without a declaration)".to_string(),
        DeclStatus::NotReached => "not processed: an earlier error stopped the run".to_string(),
    }
}

/// The name of a command as written, for messages.
pub fn command_label(decl: &DeclElab) -> String {
    match &decl.name {
        Some(n) => format!("{} {n}", decl.keyword()),
        None => decl.keyword(),
    }
}

/// Elaborates the commands of `source` in `env`, adding the accepted ones to it.
pub fn declare(source: &str, env: &mut Environment) -> FileElab {
    elaborate_source(source, env, &repl_options(true))
}

/// Elaborates `term` in a copy of `env` (see the module documentation).
pub fn elaborate_term(term: &str, env: &Environment) -> TermResult {
    let mut scratch = env.clone();
    let source = format!("def {TERM_NAME} :=\n  {}\n", term.trim());
    let file = elaborate_source(&source, &mut scratch, &repl_options(true));
    let parse_error = file
        .diagnostics
        .iter()
        .find(|d| matches!(d.cause, DiagnosticCause::Parse(_)));
    if let Some(d) = parse_error {
        return TermResult::NotElaborated(diagnostic_sentence(d));
    }
    let [decl] = file.decls.as_slice() else {
        return TermResult::NotElaborated(format!(
            "parse error: the input is not one term ({} commands)",
            file.decls.len()
        ));
    };
    let value = decl
        .kernel_name
        .as_ref()
        .and_then(|n| scratch.find(n))
        .and_then(|c| c.value().cloned());
    // A term is elaborated only when it is accepted with nothing admitted but the user's own
    // `sorry`: the frontend's recovery (a synthetic sorry for a term that failed) is not a
    // result to show.
    let term_ok = match decl.status {
        DeclStatus::Admitted(reasons) => reasons.iter().all(|r| r == AdmitReason::UserSorry),
        status => accepted(status),
    };
    match (term_ok, &decl.ty, value) {
        (true, Some(ty), Some(value)) => TermResult::Elaborated {
            value,
            ty: ty.clone(),
        },
        _ => TermResult::NotElaborated(
            file.diagnostics
                .iter()
                .find(|d| d.decl == Some(0))
                .map(diagnostic_sentence)
                .unwrap_or_else(|| status_sentence(&file, 0)),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::{environment, EnvSetup};

    #[test]
    fn a_term_of_the_prelude_elaborates() {
        let (env, _) = environment(EnvSetup::Prelude);
        match elaborate_term("Nat.succ Nat.zero", &env) {
            TermResult::Elaborated { ty, .. } => {
                let text = crate::tactic::trace::render::print_expr(
                    &env,
                    &ty,
                    &std::collections::HashMap::new(),
                );
                assert_eq!(text, "Nat")
            }
            TermResult::NotElaborated(why) => panic!("{why}"),
        }
        assert!(env.find(&oxilean_kernel::Name::str(TERM_NAME)).is_none());
    }

    #[test]
    fn a_term_that_does_not_elaborate_names_why() {
        let (env, _) = environment(EnvSetup::Prelude);
        match elaborate_term("no_such_constant_xyz", &env) {
            TermResult::NotElaborated(why) => {
                assert!(why.contains("no_such_constant_xyz"), "{why}");
                assert!(!why.contains("NameNotFound"), "{why}");
            }
            TermResult::Elaborated { .. } => panic!("an unknown name elaborated"),
        }
    }

    #[test]
    fn a_declaration_that_parses_but_does_not_elaborate_is_not_accepted() {
        let (mut env, _) = environment(EnvSetup::Prelude);
        let file = declare(
            "theorem bad (n : Nat) : n = no_such_thing := rfl\n",
            &mut env,
        );
        assert_eq!(file.decls.len(), 1);
        assert!(!accepted(file.decls[0].status));
        let s = status_sentence(&file, 0);
        assert!(s.starts_with("not "), "{s}");
        assert!(env.find(&oxilean_kernel::Name::str("bad")).is_none());
        let ok = declare("theorem good (p : Prop) (hp : p) : p := hp\n", &mut env);
        assert_eq!(status_sentence(&ok, 0), "accepted: checked by the kernel");
    }
}
