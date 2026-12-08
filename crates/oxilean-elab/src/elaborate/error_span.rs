//! The source span of the last elaboration error, kept beside the error instead of inside it.
//!
//! [`ElabError`] carries no position, and changing its variants would change every `match` on
//! them (some elaboration paths recover from one variant and try another route). Instead,
//! [`super::elaborate_expr`] reports every error that leaves a surface node here, and
//! [`crate::elab_decl::elaborate_decl_located`] reads the span after a declaration failed.
//!
//! # Which node is reported
//!
//! The innermost node from which the final error propagated unchanged. When an error leaves a
//! node `N`:
//! - if the recorded error is the same error (equal `Debug` text) and its span lies inside `N`,
//!   the record is kept: the error came out of a child of `N` and `N` passed it on;
//! - otherwise `N` and its error replace the record: `N` produced a new error (its own, or a
//!   child's error rewritten), or the record is a stale one from an attempt that was recovered.
//!
//! The record is per thread and reset by [`reset`] at the start of each declaration.

use super::types::ElabError;
use oxilean_parse::Span;
use std::cell::RefCell;

/// The recorded error: where it left a surface node and its `Debug` text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorSpan {
    /// Span (character offsets) of the innermost node the error left.
    pub span: Span,
    /// Where Lean reports the error: the node itself, or a part of it (the field name of an
    /// unknown field, `foo` in `xs.foo`).
    pub report: Span,
    /// `format!("{:?}", error)` of the error.
    pub error_debug: String,
}

thread_local! {
    static LAST: RefCell<Option<ErrorSpan>> = const { RefCell::new(None) };
}

/// Clears the record.
pub fn reset() {
    LAST.with(|last| *last.borrow_mut() = None);
}

/// The record, if an error left a surface node since the last [`reset`].
pub fn last() -> Option<ErrorSpan> {
    LAST.with(|last| last.borrow().clone())
}

/// Whether `inner` lies inside `outer` (character offsets, end exclusive).
fn contains(outer: &Span, inner: &Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// Records that `error` left the surface node at `span` (see the module documentation).
#[cfg(test)]
pub(super) fn record(span: &Span, error: &ElabError) {
    record_at(span, span, error);
}

/// [`record`], with the place Lean reports the error at (`report`, inside `span`).
pub(super) fn record_at(span: &Span, report: &Span, error: &ElabError) {
    let error_debug = format!("{:?}", error);
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        let keep = matches!(
            last.as_ref(),
            Some(rec) if rec.error_debug == error_debug && contains(span, &rec.span)
        );
        if !keep {
            *last = Some(ErrorSpan {
                span: span.clone(),
                report: report.clone(),
                error_debug,
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(start: usize, end: usize) -> Span {
        Span::new(start, end, 1, start + 1)
    }

    #[test]
    fn inner_node_of_a_propagated_error_is_kept() {
        reset();
        let err = ElabError::could_not_check("x");
        record(&span(10, 11), &err);
        record(&span(5, 20), &err);
        record(&span(0, 30), &err);
        assert_eq!(last().map(|r| r.span), Some(span(10, 11)));
    }

    #[test]
    fn a_new_error_replaces_the_record() {
        reset();
        record(&span(10, 11), &ElabError::could_not_check("x"));
        record(&span(5, 20), &ElabError::not_elaborated("rewritten"));
        assert_eq!(last().map(|r| r.span), Some(span(5, 20)));
    }

    #[test]
    fn a_stale_record_outside_the_node_is_replaced() {
        reset();
        let err = ElabError::could_not_check("x");
        record(&span(40, 41), &err);
        record(&span(5, 20), &err);
        assert_eq!(last().map(|r| r.span), Some(span(5, 20)));
    }

    #[test]
    fn reset_clears() {
        record(&span(1, 2), &ElabError::not_elaborated("e"));
        reset();
        assert_eq!(last(), None);
    }
}
