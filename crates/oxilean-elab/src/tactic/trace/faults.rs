//! Planted faults for the gates of the traced tactics and of the admitted proofs
//! (`tests/step_oracle.rs`, the frontend's admitted tests).
//!
//! A fault is switched on for the current thread with `with_fault`; the code paths below check
//! [`active`]. With no fault switched on (always, outside the gates' fault tests) nothing changes.
//!
//! Test machinery, not API: the module is private to the crate. `with_fault` and [`TraceFault`]
//! are public (as `oxilean_elab::tactic::trace::{with_fault, TraceFault}`) only with the feature
//! `planted-faults`, which the crate's own tests and the gates of other crates switch on through
//! their dev-dependencies. Without it (a normal build, and the published documentation)
//! `with_fault` does not exist and [`active`] is the constant `false`.

#[cfg(any(test, feature = "planted-faults"))]
use std::cell::Cell;

/// A deliberate defect the gates must catch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceFault {
    /// Goal keys take their run number from the process-global goal counter instead of the step
    /// run: keys differ between two elaborations of the same source.
    KeysFromGlobalCounter,
    /// `intro` moves the body of the binder into the target without instantiating the bound
    /// variable: a dependent goal prints a loose `#0`.
    IntroWithoutInstantiation,
    /// A failing step stops the whole trace: no recovery at `·`, `case`, nested `by` blocks.
    FailureStopsTrace,
    /// `exact` is forgotten: every `exact` step is the named outcome `unsupported tactic: exact`
    /// (the pin of the unsupported counts must catch the growth).
    ForgetExact,
    /// The frontend reports a declaration's "has tactic errors" error although its failing steps
    /// were reported already (the duplicate the frontend drops; in an admitting session, an
    /// extra error on a declaration admitted after a failed proof).
    ExplainedErrorReportedAgain,
    /// A declaration with an admitted proof is checked by the kernel but not added to the
    /// environment: a later command that uses it fails.
    AdmittedNotAdded,
    /// A tactic proof without a proof term is reported as checked: no `Unverified` diagnostic,
    /// and the status is `Checked` unless another reason is present.
    UnverifiedAsChecked,
    /// The user's `sorry` is reported as an unverified tactic proof.
    UserSorryAsUnverified,
    /// A declaration's name range (where its warnings go) is the whole command.
    SelectionAtCommand,
    /// Nothing is admitted: the elaborator behaves as without an admitting session (a solved
    /// tactic proof is a placeholder, which fails the command).
    NoAdmitting,
    /// `intro a b c` runs as one part covering every name instead of one part per name.
    MergedIntroParts,
    /// `rw [r₁, r₂]` records no part for its rules.
    RwRulePartsDropped,
    /// The alternatives of `cases … with` / `induction … with` run without a header step.
    AltHeadersWithoutStep,
    /// A `case tag =>` header step covers the whole `case` (its body too).
    CaseHeaderCoversBody,
    /// The traced steps measure their time whatever the frontend's `timing` option says.
    TimingIgnoresOption,
    /// A placeholder is the bare constant `sorry` instead of a labelled `sorryAx`.
    BareSorry,
    /// A failed term is reported at its tactic's range instead of its own.
    TermErrorAtStepRange,
    /// A term of `exact` / `apply` / `refine` that fails to elaborate fails the tactic instead
    /// of standing as `sorry` (Lean's `errToSorry`): the steps after it are not run.
    TermErrorNotSorried,
    /// A declaration whose term failed is not added to the environment.
    FailedDeclNotAdded,
    /// A `rw` stopped by a failed rule term does not report the goals it leaves as "unsolved
    /// goals" at its `by` block.
    AbortWithoutUnsolvedGoals,
    /// A binder's scope is not closed: its local stays in the context of the nodes after it
    /// (term information, `crate::info_tree::terms`).
    TermScopeNotClosed,
    /// A pattern variable is recorded at the range of its whole pattern.
    TermPatternWholeRange,
    /// A reference to a local is resolved to the outermost local of its name (the shadowed one).
    TermRefShadowed,
    /// Recording a term changes the elaboration: it takes a fresh free variable from the
    /// context (shifting the numbering of every later local).
    TermRecordingSideEffect,
    /// A tactic whose term needs a construct OxiLean does not elaborate yet is a failure of the
    /// user's proof instead of the named outcome "unsupported" (GK-B04).
    UnsupportedTermAsFailure,
    /// An error message shows the Rust `Debug` form of the elaborator's error
    /// (`NameNotFound("+")`) instead of its text (GK-M07).
    DebugErrorText,
    /// A declaration stopped by a construct OxiLean does not elaborate yet gets the status
    /// "elaboration error" instead of "unsupported" (GK-M07).
    UnsupportedDeclAsError,
}

#[cfg(any(test, feature = "planted-faults"))]
thread_local! {
    static FAULT: Cell<Option<TraceFault>> = const { Cell::new(None) };
}

/// Runs `f` with `fault` switched on for this thread.
#[cfg(any(test, feature = "planted-faults"))]
pub fn with_fault<R>(fault: TraceFault, f: impl FnOnce() -> R) -> R {
    let before = FAULT.with(|c| c.replace(Some(fault)));
    let out = f();
    FAULT.with(|c| c.set(before));
    out
}

/// Whether `fault` is switched on for this thread.
#[cfg(any(test, feature = "planted-faults"))]
pub(crate) fn active(fault: TraceFault) -> bool {
    FAULT.with(|c| c.get() == Some(fault))
}

/// Whether `fault` is switched on for this thread: never, without the feature `planted-faults`.
#[cfg(not(any(test, feature = "planted-faults")))]
pub(crate) fn active(_fault: TraceFault) -> bool {
    false
}
