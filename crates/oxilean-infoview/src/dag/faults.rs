//! Planted faults for the gates of this crate's analyses: each one breaks a rule on purpose, and
//! a named test must turn red under it. Off unless a test switches one on with `with_fault`,
//! for the current thread only.
//!
//! Test machinery, not API: crate-private; `dag::{with_fault, AnalysisFault}` are public only
//! with the feature `planted-faults` (see `crate::faults`). Without it [`active`] is `false`.

#[cfg(any(test, feature = "planted-faults"))]
use std::cell::Cell;

/// A planted fault of the analyses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisFault {
    /// The current node is the outermost step that covers the cursor instead of the innermost
    /// (breaks the cursor gate).
    OutermostStep,
    /// A node's lineage parent is its syntactically enclosing step instead of the creator of its
    /// focused goal (breaks the lineage gate).
    ParentFromSyntax,
    /// Goal diffs ignore hypotheses (breaks the diff gate).
    DiffWithoutHyps,
    /// The steps inside a bullet (or another focusing step) hang under the creator of their
    /// goal, beside the bullet, instead of under it (breaks the bullet-nesting check).
    BulletChildrenAsSiblings,
    /// Data flow: the `else` branch of an `if` hangs under the condition instead of the `if`
    /// (breaks the if/match structure check).
    ElseOnCondition,
    /// Data flow: every binder of the declaration is listed as visible at every node, the
    /// names of sibling scopes included (breaks the visible-scope check).
    SiblingScopeVisible,
    /// Effect flow: a cursor inside a `do` block gets `not_applicable` instead of `unsupported`
    /// (breaks the effect-slot positions).
    DoNotApplicable,
    /// Data flow: the flow graphs are analysed again on every cursor move instead of once per
    /// elaboration and declaration (breaks the build-count check).
    FlowCacheBypass,
    /// Data flow: the current node is the outermost node holding the cursor instead of the
    /// innermost (breaks the current-node check).
    OutermostFlowNode,
    /// Data flow: a lambda's binder range is the whole `fun` instead of the bound name
    /// (breaks the oracle binder check).
    LambdaBinderWholeRange,
    /// The elaborated header: where the elaborator stopped is ignored and the header is
    /// reported as elaborated (breaks the signature check).
    SignatureIgnoresStops,
    /// On a later step inside a block that a failure stopped, the cursor shows the After side of
    /// the step around it that recovers, with its goals, instead of the stopped step holding the
    /// body (breaks the `positions-after-stop` check of `tests/not_run.rs`).
    NoStoppedInside,
}

#[cfg(any(test, feature = "planted-faults"))]
thread_local! {
    static ACTIVE: Cell<Option<AnalysisFault>> = const { Cell::new(None) };
}

/// Whether `fault` is planted on this thread.
#[cfg(any(test, feature = "planted-faults"))]
pub(crate) fn active(fault: AnalysisFault) -> bool {
    ACTIVE.with(|a| a.get() == Some(fault))
}

/// Whether `fault` is planted on this thread: never, without the feature `planted-faults`.
#[cfg(not(any(test, feature = "planted-faults")))]
pub(crate) fn active(_fault: AnalysisFault) -> bool {
    false
}

/// Runs `f` with `fault` planted on this thread.
#[cfg(any(test, feature = "planted-faults"))]
pub fn with_fault<T>(fault: AnalysisFault, f: impl FnOnce() -> T) -> T {
    struct Reset(Option<AnalysisFault>);
    impl Drop for Reset {
        fn drop(&mut self) {
            let previous = self.0;
            ACTIVE.with(|a| a.set(previous));
        }
    }
    let previous = ACTIVE.with(|a| a.replace(Some(fault)));
    let _reset = Reset(previous);
    f()
}
