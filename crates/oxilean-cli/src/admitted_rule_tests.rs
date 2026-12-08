//! The rule of the commands that promise verification (`oxilean check`, the build step) on
//! admitted proofs, and the LSP analysis, which shows them (see
//! `oxilean_elab::frontend::FileElab::first_blocker`).

use crate::build::{BuildConfig, BuildExecutor, BuildGraph, BuildStatus};
use crate::commands::check_source;
use crate::lsp::analysis::elaborate_document;
use oxilean_elab::frontend::{self, EnvSetup, FrontendOptions};

const USER_SORRY: &str = "theorem t (p : Prop) : p := sorry\n";
const TACTIC_PROOF: &str = "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
const FAILED_PROOF: &str = "theorem t (p q : Prop) (hp : p) : q := by\n  exact hp\n";
const TERM_PROOF: &str = "theorem t (p : Prop) (hp : p) : p := hp\n";

#[test]
fn check_passes_on_the_user_s_sorry_only() {
    assert!(check_source(USER_SORRY).is_ok());
    assert!(check_source(TERM_PROOF).is_ok());
}

#[test]
fn check_fails_on_a_tactic_proof_the_kernel_did_not_check() {
    match check_source(TACTIC_PROOF) {
        // The diagnostic's own text (`oxilean_elab::verdict::present` made it final).
        Err(e) => assert!(e.message.starts_with("unverified proof: "), "{}", e.message),
        Ok(()) => panic!("a file with an unverified tactic proof passed `oxilean check`"),
    }
}

#[test]
fn check_fails_on_a_failed_proof_with_its_tactic_error() {
    match check_source(FAILED_PROOF) {
        // Lean's own message for `exact hp` against `q` (the user's error, certified).
        Err(e) => assert!(
            e.message.starts_with("Type mismatch\n  hp\n"),
            "{}",
            e.message
        ),
        Ok(()) => panic!("a failed proof passed `oxilean check`"),
    }
}

fn build_step(source: &str) -> (BuildStatus, Vec<String>) {
    let executor = BuildExecutor::new(
        BuildConfig::for_project(&std::env::temp_dir()),
        BuildGraph::new(),
    );
    let (mut env, _) = frontend::environment(EnvSetup::Prelude);
    executor.check_module_source("Main", source, &mut env, &FrontendOptions::check_command())
}

#[test]
fn the_build_step_follows_the_same_rule() {
    assert_eq!(build_step(USER_SORRY).0, BuildStatus::Success);
    let (status, diagnostics) = build_step(TACTIC_PROOF);
    assert_eq!(status, BuildStatus::Failure);
    assert!(
        diagnostics
            .first()
            .is_some_and(|d| d.starts_with("unverified proof: ")),
        "{diagnostics:?}"
    );
    assert_eq!(build_step(FAILED_PROOF).0, BuildStatus::Failure);
}

#[test]
fn the_lsp_analysis_shows_admitted_proofs_as_warnings() {
    use crate::lsp::lsp_types::DiagnosticSeverity;
    let (decls, _, diagnostics) = elaborate_document(TACTIC_PROOF);
    // The declaration exists for the commands after it, and the outcome is a warning.
    assert_eq!(decls.len(), 1, "{decls:?}");
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].severity, DiagnosticSeverity::Warning);
    assert!(diagnostics[0].message.starts_with("unverified proof: "));
    let (_, _, diagnostics) = elaborate_document(USER_SORRY);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].message, "declaration uses `sorry`");
    assert_eq!(diagnostics[0].severity, DiagnosticSeverity::Warning);
}
