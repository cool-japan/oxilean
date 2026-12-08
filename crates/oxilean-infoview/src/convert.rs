//! From the back end's types (`oxilean_elab::frontend`, `oxilean_elab::tactic::trace`) to the
//! protocol's plain data. Nothing here keeps a kernel term: the protocol carries strings only.

use crate::protocol::{
    Binder, BinderKind, DeclStatus, Diagnostic, Goal, Hypothesis, Position, Range, Severity,
    Signature, Stage, StepError, StepErrorKind, TacticRef,
};
use oxilean_elab::frontend::{self, DiagnosticCause, FileElab, FrontendDiagnostic};
use oxilean_elab::tactic::trace;
use oxilean_parse::{ByteRange, Decl, PositionMap, Span};
use std::time::Duration;

/// The position of byte offset `byte` (clamped to the text).
pub fn position(map: &PositionMap, byte: usize) -> Position {
    let byte = map.floor_char_boundary(byte.min(map.len_bytes()));
    let lsp = map.byte_to_lsp(byte);
    Position {
        line: lsp.line,
        character: lsp.character,
        byte: Some(byte),
    }
}

/// The range of the byte range `bytes`.
pub fn range(map: &PositionMap, bytes: ByteRange) -> Range {
    Range {
        start: position(map, bytes.start),
        end: position(map, bytes.end.max(bytes.start)),
    }
}

/// The byte range of a step: its own, else its character span mapped.
pub fn step_bytes(map: &PositionMap, step: &trace::TraceStep) -> ByteRange {
    match step.bytes {
        Some(b) => b,
        None => map.span_to_bytes(&step.span),
    }
}

/// A duration in whole microseconds.
pub fn micros(d: Option<Duration>) -> Option<u64> {
    d.map(|d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

/// A goal as the protocol carries it.
pub fn goal(view: &trace::GoalView) -> Goal {
    Goal {
        key: view.key.to_string(),
        parent: view.parent.as_ref().map(|k| k.to_string()),
        user_name: view.user_name.clone(),
        hyp_names: view.hyp_names.clone(),
        hyps: view
            .hyps
            .iter()
            .map(|h| Hypothesis {
                names: h.names.clone(),
                ty: h.ty.clone(),
                value: h.value.clone(),
            })
            .collect(),
        target: view.target.clone(),
        pretty: view.pretty.clone(),
        printers_agree: view.printers_agree,
    }
}

/// The goals of a step side.
pub fn goals(views: &[trace::GoalView]) -> Vec<Goal> {
    views.iter().map(goal).collect()
}

/// A step error as the protocol carries it.
///
/// A step OxiLean could not check (`NotChecked`, a named outcome) is sent as `Unsupported` of
/// the step's tactic `tactic` with its message, which every client prints in place of the
/// default sentence; the protocol does not change.
pub fn step_error(error: &trace::StepError, tactic: &str) -> StepError {
    StepError {
        kind: match &error.kind {
            trace::StepErrorKind::Failed(_) => StepErrorKind::Failed,
            trace::StepErrorKind::Unsupported(name) => StepErrorKind::Unsupported {
                tactic: name.clone(),
            },
            trace::StepErrorKind::NotChecked(_) => StepErrorKind::Unsupported {
                tactic: tactic.to_string(),
            },
            trace::StepErrorKind::UnsolvedGoals(_) => StepErrorKind::UnsolvedGoals,
        },
        message: error.message.clone(),
        reported: error.reported,
    }
}

/// A declaration status as the protocol carries it.
pub fn status(status: frontend::DeclStatus) -> DeclStatus {
    match status {
        frontend::DeclStatus::Checked => DeclStatus::Checked,
        frontend::DeclStatus::Admitted(r) => DeclStatus::Admitted {
            user_sorry: r.user_sorry,
            proof_failed: r.proof_failed,
            without_term: r.without_term,
            elab_error: r.elab_error,
            unimplemented: r.unimplemented,
            unsupported_tactic: r.unsupported_tactic,
        },
        frontend::DeclStatus::Elaborated => DeclStatus::Elaborated,
        frontend::DeclStatus::ElabError => DeclStatus::ElabError,
        frontend::DeclStatus::Unsupported => DeclStatus::Unsupported,
        frontend::DeclStatus::KernelError => DeclStatus::KernelError,
        frontend::DeclStatus::NoDeclaration => DeclStatus::NoDeclaration,
        frontend::DeclStatus::NotReached => DeclStatus::NotReached,
        // A status of a newer oxilean-elab.
        _ => DeclStatus::Unknown,
    }
}

/// The stage of a diagnostic cause.
pub fn stage(cause: &DiagnosticCause) -> Stage {
    match cause {
        DiagnosticCause::Parse(_) => Stage::Parse,
        DiagnosticCause::Elaboration(_) => Stage::Elaboration,
        DiagnosticCause::Kernel(_) => Stage::Kernel,
        DiagnosticCause::Tactic(_) => Stage::Tactic,
        DiagnosticCause::UsesSorry(_) => Stage::Sorry,
        DiagnosticCause::Unverified(_) => Stage::Unverified,
        DiagnosticCause::Unimplemented(_) => Stage::Unimplemented,
        DiagnosticCause::Answer(_) => Stage::Elaboration,
        // A cause of a newer oxilean-elab.
        _ => Stage::Unknown,
    }
}

/// A diagnostic as the protocol carries it.
pub fn diagnostic(map: &PositionMap, d: &FrontendDiagnostic) -> Diagnostic {
    Diagnostic {
        severity: match d.severity {
            frontend::Severity::Error => Severity::Error,
            frontend::Severity::Warning => Severity::Warning,
            frontend::Severity::Information => Severity::Information,
            // A severity of a newer oxilean-elab.
            _ => Severity::Unknown,
        },
        stage: stage(&d.cause),
        message: d.message.clone(),
        range: range(map, d.bytes),
        decl: d.decl,
        precise: d.precise,
        tactic: match &d.cause {
            DiagnosticCause::Tactic(t) => Some(TacticRef {
                node: t.step,
                path: t.path.clone(),
                tactic: t.tactic.clone(),
                error: step_error(&t.error, &t.tactic),
            }),
            _ => None,
        },
    }
}

/// Every diagnostic of declaration `index`.
pub fn decl_diagnostics(file: &FileElab, index: usize) -> Vec<Diagnostic> {
    file.diagnostics
        .iter()
        .filter(|d| d.decl == Some(index))
        .map(|d| diagnostic(&file.positions, d))
        .collect()
}

/// The source text of a character span (empty when the span is outside the text).
fn span_text(map: &PositionMap, span: &Span) -> String {
    let bytes = map.span_to_bytes(span);
    map.text()
        .get(bytes.start..bytes.end.max(bytes.start))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn binder_kind(kind: &oxilean_parse::BinderKind) -> BinderKind {
    match kind {
        oxilean_parse::BinderKind::Default => BinderKind::Explicit,
        oxilean_parse::BinderKind::Implicit => BinderKind::Implicit,
        oxilean_parse::BinderKind::Instance => BinderKind::Instance,
        oxilean_parse::BinderKind::StrictImplicit => BinderKind::StrictImplicit,
    }
}

/// The parameters and the type of a declaration, as written.
pub fn signature(map: &PositionMap, decl: &Decl) -> Signature {
    let (binders, ty) = match decl {
        Decl::Theorem { binders, ty, .. } | Decl::Axiom { binders, ty, .. } => {
            (binders.as_slice(), Some(ty))
        }
        Decl::Definition { binders, ty, .. } => (binders.as_slice(), ty.as_ref()),
        _ => (&[][..], None),
    };
    Signature {
        binders: binders
            .iter()
            .map(|b| Binder {
                name: b.name.clone(),
                binder: binder_kind(&b.info),
                ty: b.ty.as_ref().map(|t| span_text(map, &t.span)),
            })
            .collect(),
        ty: ty.map(|t| span_text(map, &t.span)),
        elaborated: None,
    }
}
