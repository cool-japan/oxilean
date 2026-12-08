//! The `#`-commands (decision D5 of round 3 of the infoview fixes): they declare nothing.
//!
//! - `#check e` answers as Lean's `elabCheckCore` does (`Lean/Elab/BuiltinCommand.lean`), with
//!   an information message at the keyword: the signature of the constant for an identifier
//!   (`Nat.succ (n : Nat) : Nat`), `e : T` for any other term (`fun n => n.succ : Nat → Nat`).
//!   A certified error in `e` (an unknown name the names verdict certifies) is the user's error,
//!   as in Lean; any other failure is an information that OxiLean could not elaborate the term.
//! - Every other `#`-command (`#eval`, `#reduce`, `#print`, `#print axioms`, `#synth`, …) is not
//!   run: its argument is not elaborated, and an information message names what OxiLean does not
//!   do. None of them makes `oxilean check` fail.

use super::pipeline::push_decl_error;
use super::types::{DeclElab, DeclStatus, DiagnosticCause, FileElab};
use crate::elab_decl::elaborate_check_located;
use crate::tactic::trace::pp::Printer;
use crate::verdict::{present, Blame, Limit, LimitKind, Place, Site};
use oxilean_kernel::{Environment, Expr};
use oxilean_parse::{ByteRange, Located, SurfaceExpr};
use std::collections::HashMap;

/// Runs the `#`-command `#cmd arg` of `decl`; returns whether it raised an error (only a
/// certified error of the user inside `#check`).
pub(super) fn hash_command(
    out: &mut FileElab,
    decl: &mut DeclElab,
    index: usize,
    env: &Environment,
    cmd: &str,
    arg: &Located<SurfaceExpr>,
) -> bool {
    decl.status = DeclStatus::NoDeclaration;
    if cmd != "check" {
        let (what, whole) = not_run(cmd, arg);
        let place = place_of(out, decl, index, cmd, whole);
        let limit = Limit::new(LimitKind::CommandNotRun, what.clone());
        let cause =
            DiagnosticCause::Elaboration(crate::elab_decl::DeclElabError::Limit(limit.clone()));
        out.diagnostics.push(present(
            Blame::Limit(limit),
            Site::Command,
            &what,
            cause,
            place,
        ));
        return false;
    }
    match check(env, arg) {
        Ok(answer) => {
            let place = place_of(out, decl, index, cmd, false);
            let cause = DiagnosticCause::Answer(answer.clone());
            out.diagnostics
                .push(present(Blame::Answer, Site::Command, &answer, cause, place));
            false
        }
        Err(Failure::User(located)) => {
            decl.status = DeclStatus::ElabError;
            let message = located.error.to_string();
            push_decl_error(
                out,
                decl,
                index,
                DiagnosticCause::Elaboration(located.error),
                message,
                located.span,
            );
            true
        }
        Err(Failure::Limit(what)) => {
            let what = format!("OxiLean could not elaborate the term of `#check`: {what}");
            let place = place_of(out, decl, index, cmd, false);
            let limit = Limit::new(LimitKind::CouldNotCheck, what.clone());
            let cause =
                DiagnosticCause::Elaboration(crate::elab_decl::DeclElabError::Limit(limit.clone()));
            out.diagnostics.push(present(
                Blame::Limit(limit),
                Site::Command,
                &what,
                cause,
                place,
            ));
            false
        }
    }
}

/// Why `#check` gave no answer.
enum Failure {
    /// An error of the user's text, with its certificate (Lean reports it too).
    User(crate::elab_decl::LocatedDeclElabError),
    /// What OxiLean could not do.
    Limit(String),
}

/// The answer of `#check arg`.
fn check(env: &Environment, arg: &Located<SurfaceExpr>) -> Result<String, Failure> {
    let (val, ty) = match crate::elaborate::term_info::armed(|| elaborate_check_located(env, arg)) {
        Ok(answer) => answer,
        Err(located) if located.error.blame().is_user() => return Err(Failure::User(located)),
        Err(located) => return Err(Failure::Limit(located.error.to_string())),
    };
    let mut printer = Printer::new(env, HashMap::new());
    let answer = match (is_identifier(arg), &val) {
        // `#check c` for a constant: its signature (`delabConstWithSignature`).
        (true, Expr::Const(name, _)) => match env.find(name) {
            Some(info) => printer.signature(&name.to_string(), info.ty()),
            None => format!("{} : {}", printer.print(&val), printer.print(&ty)),
        },
        _ => format!("{} : {}", printer.print(&val), printer.print(&ty)),
    };
    crate::verdict::distinct::print_user(answer).ok_or_else(|| {
        Failure::Limit("OxiLean's printer cannot print the term or its type".to_string())
    })
}

/// Whether `e` is an identifier as Lean's `#check` reads one (`$id:ident`): a name, dotted or
/// not, without `@`.
fn is_identifier(e: &Located<SurfaceExpr>) -> bool {
    match &e.value {
        SurfaceExpr::Var(_) => true,
        SurfaceExpr::Proj(inner, _) => is_identifier(inner),
        _ => false,
    }
}

/// The sentence of a `#`-command OxiLean does not run, and whether Lean reports at the whole
/// command (`#synth`) rather than at its keyword.
fn not_run(cmd: &str, arg: &Located<SurfaceExpr>) -> (String, bool) {
    let axioms = cmd == "print" && head_is(arg, "axioms");
    let (shown, what, whole) = match cmd {
        "eval" => (
            "#eval",
            "Lean evaluates the term and prints its value here",
            false,
        ),
        "reduce" => ("#reduce", "Lean prints the reduced term here", false),
        "print" if axioms => (
            "#print axioms",
            "Lean prints the axioms the declaration depends on here",
            false,
        ),
        "print" => ("#print", "Lean prints the declaration here", false),
        "synth" => (
            "#synth",
            "Lean prints the instance it synthesizes here",
            true,
        ),
        _ => ("", "", false),
    };
    if shown.is_empty() {
        return (format!("OxiLean does not run `#{cmd}` yet"), false);
    }
    (
        format!("OxiLean does not run `{shown}` yet ({what})"),
        whole,
    )
}

/// Whether the head of the application `e` is the identifier `name`.
fn head_is(e: &Located<SurfaceExpr>, name: &str) -> bool {
    match &e.value {
        SurfaceExpr::Var(n) => n == name,
        SurfaceExpr::App(f, _) => head_is(f, name),
        _ => false,
    }
}

/// Where Lean reports the message of `#cmd`: its keyword, or the whole command.
fn place_of(out: &FileElab, decl: &DeclElab, index: usize, cmd: &str, whole: bool) -> Place {
    let bytes = if whole {
        decl.bytes
    } else {
        let start = decl.bytes.start;
        ByteRange {
            start,
            end: (start + 1 + cmd.len()).min(decl.bytes.end),
        }
    };
    Place {
        decl: Some(index),
        span: out.positions.bytes_to_span(bytes),
        bytes,
        range: out.positions.bytes_to_lsp(bytes),
        precise: true,
    }
}
