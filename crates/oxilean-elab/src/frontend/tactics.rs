//! The traced tactic steps of a command in the frontend's output: diagnostics at the step ranges
//! and `TacticInfo` nodes in the info tree.

use super::types::{DeclElab, DiagnosticCause, FileElab, FrontendDiagnostic, Severity};
use crate::info_tree::InfoTreeBuilder;
use crate::tactic::trace::infos::push_trace_infos;
use crate::tactic::trace::{DeclTrace, StepError, StepErrorKind, StepKind, TraceStep};
use std::fmt;

/// A tactic step's error, as a diagnostic: the step (an index into the steps of
/// [`DeclElab::trace`]) and its error.
#[derive(Clone, Debug)]
pub struct TacticDiagnostic {
    /// The step's index in [`DeclTrace::steps`] of the command's trace.
    pub step: usize,
    /// The written path of the step's tactic, when it has one.
    pub path: Option<Vec<usize>>,
    /// The step's tactic name (`exact`, `·`, `case`, `by`, …).
    pub tactic: String,
    /// The error.
    pub error: StepError,
}

impl fmt::Display for TacticDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.error.message)
    }
}

impl std::error::Error for TacticDiagnostic {}

/// Reports the reported step errors of `trace` (the command at `index`) as diagnostics: at the
/// failed term inside the tactic when the error is a term's ([`StepError::at`]), else at the
/// step's range.
pub(super) fn push_step_diagnostics(out: &mut FileElab, index: usize, trace: &DeclTrace) {
    for (step, error) in trace.reported_errors() {
        let (span, bytes) = match &error.at {
            Some(at) => (at.clone(), out.positions.span_to_bytes(at)),
            None => (
                step.span.clone(),
                match step.bytes {
                    Some(b) => b,
                    None => out.positions.span_to_bytes(&step.span),
                },
            ),
        };
        let range = out.positions.bytes_to_lsp(bytes);
        let diagnostic = TacticDiagnostic {
            step: step.id,
            path: step.path.clone(),
            tactic: step.name.clone(),
            error: error.clone(),
        };
        let body = diagnostic.to_string();
        out.diagnostics.push(crate::verdict::present_cause(
            DiagnosticCause::Tactic(diagnostic),
            &body,
            crate::verdict::Place {
                decl: Some(index),
                span,
                bytes,
                range,
                precise: true,
            },
        ));
    }
}

/// Whether the command's elaboration error is explained by its step errors: a `by` block that
/// failed leaves its proof unassigned, which the declaration elaborator reports again.
pub(super) fn explained_by_steps(trace: &DeclTrace) -> bool {
    trace.reported_errors().next().is_some()
}

/// The number of steps of `trace` that are the named outcome `unsupported tactic: <name>`.
pub fn unsupported_steps(trace: &DeclTrace) -> usize {
    trace
        .steps
        .iter()
        .filter(|s| {
            matches!(
                s.error.as_ref().map(|e| &e.kind),
                Some(StepErrorKind::Unsupported(_))
            )
        })
        .count()
}

/// Adds the steps of `trace` to the info tree under the current node (the command's
/// `CommandInfo`): one `TacticInfo` per step at its byte range, nested as the steps are.
pub(super) fn push_tactic_infos(
    builder: &mut InfoTreeBuilder,
    positions: &oxilean_parse::PositionMap,
    trace: &DeclTrace,
) {
    push_trace_infos(builder, trace, &|step: &TraceStep| {
        let bytes = match step.bytes {
            Some(b) => b,
            None => positions.span_to_bytes(&step.span),
        };
        (bytes.start, bytes.end)
    });
}

/// The steps of the command `decl` whose range holds the byte offset `byte`, innermost last.
pub fn steps_at_byte(decl: &DeclElab, byte: usize) -> Vec<&TraceStep> {
    let Some(trace) = &decl.trace else {
        return Vec::new();
    };
    let mut out: Vec<&TraceStep> = trace
        .steps
        .iter()
        .filter(|s| s.kind != StepKind::Block || s.parent.is_none())
        .filter(|s| {
            s.bytes
                .is_some_and(|b| b.start <= byte && byte < b.end.max(b.start + 1))
        })
        .collect();
    out.sort_by_key(|s| {
        let len = s.bytes.map_or(usize::MAX, |b| b.end - b.start);
        (std::cmp::Reverse(len), s.id)
    });
    out
}
