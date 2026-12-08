//! Who a failure is charged to: the user's text, or a limit of OxiLean (decision D1 of round 3
//! of the infoview fixes).
//!
//! OxiLean's elaborator is the legacy one: it has no instance resolution, no metavariables with
//! postponement, no `match` compilation, no recursion, and it does not load Lean's library. So a
//! check of OxiLean that fails says nothing about Lean by itself. The rule of this module:
//!
//! **A failure is charged to the user only with a [`Certificate`]. Everything else is a named
//! outcome ([`Limit`]): OxiLean could not check or run this, and says what.**
//!
//! A certificate proves, by construction, that real Lean reports an error at the same place.
//! Only the `certify_*` functions of this module make one (the fields of [`Certificate`] are
//! private), and each of them holds the guard that makes the proof sound: the names verdict
//! ([`names`]) for an unknown name, the table of field-complete types ([`fields`]) for an
//! unknown field, the fidelity table of the tactics for goals left or no goals left, the
//! certainly distinct types of [`distinct`] for a mismatch (`exact`, `apply`, `rfl`,
//! `assumption`, and the term-mode "Type mismatch" / "Application type mismatch"), the shape
//! of a goal no rule of Lean's `contradictionCore` can use for `contradiction`, and the
//! reading guards of [`VerdictCx`] (a file whose reading is incomplete gives no certificate).
//!
//! [`present`] is the only function that maps a [`Blame`] to the severity and the surface text
//! of a diagnostic, and the only constructor of a [`crate::frontend::FrontendDiagnostic`]; the
//! command line, the language server and the terminal client print its message as it is.
//!
//! ```compile_fail,E0451
//! // A certificate cannot be written outside this module (its fields are private).
//! use oxilean_elab::verdict::{CertKind, Certificate};
//! fn forge(seal: oxilean_elab::verdict::Seal) -> Certificate {
//!     Certificate { kind: CertKind::UnknownName, seal }
//! }
//! ```
//!
//! ```compile_fail,E0603
//! // Nor can a seal, without which no `FrontendDiagnostic` exists (its field is private).
//! let _ = oxilean_elab::verdict::Seal(());
//! ```
//!
//! ```compile_fail,E0639
//! // A `FrontendDiagnostic` cannot be written outside the crate: only `present` builds one.
//! fn forge(d: oxilean_elab::frontend::FrontendDiagnostic) -> oxilean_elab::frontend::FrontendDiagnostic {
//!     oxilean_elab::frontend::FrontendDiagnostic { message: String::new(), ..d }
//! }
//! ```

pub mod distinct;
#[cfg(test)]
mod distinct_tests;
pub mod fields;
pub mod kernel;
pub mod names;
pub mod prelude_types;
mod present;
#[cfg(test)]
mod tests;

pub use kernel::kernel_reason;
pub use present::{blame_of, present, present_cause, step_not_checked, Place, Site};

use std::cell::RefCell;

/// The seal of this module: a value of it exists only where this module made one, so a type
/// with a private field of it ([`Certificate`], [`crate::frontend::FrontendDiagnostic`]) is
/// built only here.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Seal(());

/// Who a failure is charged to.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Blame {
    /// Lean reports an error here too; the certificate says why that is certain.
    User(Certificate),
    /// OxiLean could not check or run this; the user's text may be right.
    Limit(Limit),
    /// The legacy parser could not read the text.
    Parser,
    /// No failure: the answer of a `#`-command (what `#check e` prints), an information.
    Answer,
}

impl Blame {
    /// Whether the failure is charged to the user.
    pub fn is_user(&self) -> bool {
        matches!(self, Blame::User(_))
    }
    /// Whether the failure is a named outcome (a limit of OxiLean).
    pub fn is_limit(&self) -> bool {
        matches!(self, Blame::Limit(_))
    }
}

/// Proof that Lean reports an error at the same place. Only [`crate::verdict`] makes one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Certificate {
    kind: CertKind,
    seal: Seal,
}

impl Certificate {
    /// What the certificate proves.
    pub fn kind(&self) -> CertKind {
        self.kind
    }
    fn new(kind: CertKind) -> Self {
        Certificate {
            kind,
            seal: Seal(()),
        }
    }
}

/// What a certificate proves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CertKind {
    /// Lean says "Unknown identifier" / "Unknown constant": the names verdict ruled out every
    /// other source of the name.
    UnknownName,
    /// Lean says "Invalid field": the type is on the table of field-complete types.
    NoSuchField,
    /// Lean cannot unify the two types: `certainly_distinct` holds (step 3 of the design).
    DistinctTypes,
    /// Lean says "unsolved goals": every tactic that ran is on the fidelity table, and every
    /// goal left is a proposition without a metavariable.
    GoalsRemain,
    /// Lean's tactic fails on the shape of the goal (no goals left, no binder to introduce, no
    /// inductive type to split), under the same fidelity condition.
    GoalShape,
    /// A class of message confirmed against Lean's records, with its guard in code.
    Confirmed(ConfirmedClass),
    /// Lean says the name is already declared.
    DuplicateName,
    /// The text contains `sorry`.
    WrittenSorry,
}

/// The classes of message confirmed against Lean's records (`tests/verdict/sites.tsv` names
/// the fixture and declaration of each).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ConfirmedClass {
    /// A `by` whose sequence a block comment that never ends cut (Lean: "elaboration function
    /// for `by` has not been implemented").
    ByCutByComment,
    /// A bare token where Lean's partial syntax holds a tactic node ("Unexpected tactic").
    UnexpectedTactic,
    /// A sequence cut by a block comment that never ends: Lean's broken bracketed sequence
    /// reports the main goal as unsolved.
    UnfinishedSequence,
    /// `include` / `omit` of a name that is no variable of the scope.
    ScopeVariable,
    /// `case tag` with no goal of that tag, under the fidelity condition.
    CaseTagNotFound,
    /// `contradiction` failed on a goal none of whose hypotheses Lean's `contradictionCore`
    /// can use (every hypothesis type is a sort, `Nat`, or headed by a local without a value;
    /// the target holds no `False.elim`).
    ContradictionAtomsOnly,
    /// Never made outside the planted faults of the gates (`forged_certificate`): a
    /// certificate without evidence, which the corpus gate must catch.
    PlantedFault,
}

/// A limit of OxiLean: what it could not check or run, named.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Limit {
    /// Which kind of limit.
    pub kind: LimitKind,
    /// The sentence that names it (without the `not elaborated:` prefix, which
    /// [`present`] adds where it belongs).
    pub what: String,
}

impl Limit {
    /// A limit of `kind` named by `what`.
    pub fn new(kind: LimitKind, what: impl Into<String>) -> Self {
        Limit {
            kind,
            what: what.into(),
        }
    }
}

impl std::fmt::Display for Limit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.what)
    }
}

/// The kinds of limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LimitKind {
    /// A form the legacy elaborator has no machinery for.
    NotElaborated,
    /// A constant of Lean's library, which OxiLean does not load.
    LibraryConstant,
    /// Uses a declaration of this file that OxiLean did not elaborate.
    FileGap,
    /// A tactic OxiLean does not run.
    UnsupportedTactic,
    /// A check failed and no certificate exists.
    CouldNotCheck,
    /// OxiLean's kernel rejected the term the legacy elaborator built.
    KernelRejected,
    /// The reading of the file is incomplete (a reading guard of [`VerdictCx`]).
    UnreadContext,
    /// The tactic proof ran to the end; the kernel did not check it.
    NoProofTerm,
    /// A `#`-command OxiLean does not run (`#eval`, `#print`, …): an information.
    CommandNotRun,
}

/// An error charged to the user: its certificate and its message (Lean's wording).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserError {
    /// Why it is certain that Lean reports it too.
    pub cert: Certificate,
    /// The message, in Lean's wording.
    pub message: String,
    /// The name or field the error is about, when it is one (`hpp` of "Unknown identifier
    /// `hpp`").
    pub subject: Option<String>,
}

impl std::fmt::Display for UserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// What a certificate needs to know about the file and the declaration being elaborated. The
/// frontend installs one per command ([`install`]); without one (a term elaborated outside the
/// frontend) the defaults hold: no declaration, no namespace, nothing unread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerdictCx {
    /// The names of the declaration being elaborated (as written and with its namespace), and
    /// of the declarations of its `mutual` group: a use of one is recursion.
    pub decl_names: Vec<String>,
    /// The current namespace (`A.B`), if any.
    pub namespace: Option<String>,
    /// The namespaces opened by `open` and `open … in` in force here.
    pub opened: Vec<String>,
    /// The open declarations in force here, as Lean resolves names through them (`hiding`,
    /// `renaming`, `open A (x)`, `open scoped`): the elaborator's name resolution reads them.
    pub open_decls: Vec<crate::elaborate::resolve::OpenDecl>,
    /// The namespace the declaration's body is elaborated in: the current namespace extended by
    /// the prefix of the declaration's written name (Lean elaborates `def A.f` inside
    /// `namespace A`, `expandDeclNamespace?`).
    pub body_namespace: Option<String>,
    /// R1: the command after this declaration did not parse and does not start with a command
    /// keyword; its 1-based line. The text may belong to this declaration.
    pub tail_unread: Option<usize>,
    /// R2: an earlier command that may bind names was not interpreted (a command that did not
    /// parse and names nothing, a failed `variable` / `open` / `universe`); its 1-based line.
    pub names_open: Option<usize>,
    /// R3: an earlier command may have changed what later text means (`macro`, `syntax`,
    /// `notation` not read, a coercion instance, …); its 1-based line.
    pub syntax_changed: Option<usize>,
}

thread_local! {
    static CX: RefCell<VerdictCx> = RefCell::new(VerdictCx::default());
}

/// Installs `cx` for the command being elaborated (until the next [`install`] or [`clear`]).
pub fn install(cx: VerdictCx) {
    CX.with(|c| *c.borrow_mut() = cx);
}

/// Forgets the context (at the end of a file).
pub fn clear() {
    install(VerdictCx::default());
}

/// The context in force.
pub fn current() -> VerdictCx {
    CX.with(|c| c.borrow().clone())
}

fn with_cx<R>(f: impl FnOnce(&VerdictCx) -> R) -> R {
    CX.with(|c| f(&c.borrow()))
}

/// The reading guard that withholds a certificate here, if one does (R1 to R3 of the design):
/// the named outcome that says why.
fn reading_guard(names: bool) -> Option<Limit> {
    with_cx(|cx| {
        if let Some(line) = cx.tail_unread {
            return Some(Limit::new(
                LimitKind::UnreadContext,
                format!(
                    "OxiLean could not read the text that follows (line {line}), which may belong \
                     to this declaration, so it cannot tell whether Lean reports this error"
                ),
            ));
        }
        if let Some(line) = cx.syntax_changed {
            return Some(Limit::new(
                LimitKind::UnreadContext,
                format!(
                    "a command OxiLean does not interpret (line {line}) may change what this text \
                     means, so OxiLean cannot tell whether Lean reports this error"
                ),
            ));
        }
        match cx.names_open {
            Some(line) if names => Some(Limit::new(
                LimitKind::UnreadContext,
                format!(
                    "a command OxiLean did not read (line {line}) may declare names, so OxiLean \
                     cannot tell whether Lean knows this name"
                ),
            )),
            _ => None,
        }
    })
}

/// A certificate that Lean says "Unknown identifier" / "Unknown constant" for a name: given
/// after the names verdict ([`names::unknown_name`]) ruled out every other source, unless a
/// reading guard withholds it.
pub fn certify_unknown_name() -> Result<Certificate, Limit> {
    match reading_guard(true) {
        Some(limit) => Err(limit),
        None => Ok(Certificate::new(CertKind::UnknownName)),
    }
}

/// A certificate that Lean says "Invalid field `field`" on a term whose type has the head
/// `type_head`: only for the field-complete types of [`fields::FIELD_COMPLETE_TYPES`].
pub fn certify_no_such_field(type_head: &str, field: &str) -> Result<Certificate, Limit> {
    if !fields::is_field_complete(type_head) {
        return Err(Limit::new(
            LimitKind::CouldNotCheck,
            format!(
                "OxiLean does not know every field Lean has for `{type_head}`, so it cannot tell \
                 whether `{type_head}.{field}` exists"
            ),
        ));
    }
    match reading_guard(true) {
        Some(limit) => Err(limit),
        None => Ok(Certificate::new(CertKind::NoSuchField)),
    }
}

/// The evidence for a certificate about goals: whether every tactic that ran so far is on the
/// fidelity table (its goals after success are Lean's), and the goals concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoalEvidence {
    /// Every tactic that ran before is on [`TACTIC_FIDELITY`].
    pub faithful: bool,
    /// Every goal concerned is a proposition without a metavariable (for "goals left").
    pub propositions: bool,
}

/// The tactics whose goals after success are Lean's for the argument shapes OxiLean runs them
/// on (compared with real Lean's records by the step oracle). `rw` / `rewrite` are on it only
/// for a result whose target is not an equation (the walker decides: Lean's `rw` closes an
/// equation with `rfl` and may close more than OxiLean).
pub const TACTIC_FIDELITY: &[&str] = &[
    "intro",
    "intros",
    "exact",
    "apply",
    "constructor",
    "left",
    "right",
    "cases",
    "induction",
    "exists",
    "assumption",
    "rfl",
    "have",
    "specialize",
    "skip",
    "trace_state",
    "sorry",
    "admit",
    "exfalso",
    "contradiction",
    "rename_i",
    "show",
    "rw",
    "rewrite",
    // `refine ⟨?_, …⟩` and `refine f ?_ ?_`: the new goals in Lean's order (14 written `refine`
    // steps of the fixtures, all equal to Lean's records).
    "refine",
];

/// A certificate that Lean says "unsolved goals": every tactic that ran is on the fidelity
/// table and every goal left is a proposition without a metavariable.
pub fn certify_goals_remain(evidence: GoalEvidence) -> Result<Certificate, Limit> {
    if !evidence.faithful || !evidence.propositions {
        return Err(Limit::new(
            LimitKind::CouldNotCheck,
            "OxiLean has goals left at the end of this block but cannot tell whether Lean has",
        ));
    }
    match reading_guard(false) {
        Some(limit) => Err(limit),
        None => Ok(Certificate::new(CertKind::GoalsRemain)),
    }
}

/// The shapes of goal a tactic can fail on for certain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GoalShape {
    /// No goal is left for the tactic (under the fidelity condition).
    NoGoals,
    /// The target is rigid and no binder: `intro` has nothing to introduce.
    NoBinder,
    /// The type is rigid and no inductive type: `cases` / `constructor` cannot split it.
    NotInductive,
    /// An alternative names no constructor of a prelude inductive type that Lean has.
    UnknownAlternative,
    /// The target is rigid with fewer than two arguments: `rfl` finds no binary relation.
    NotRelation,
}

/// A certificate that Lean's tactic fails on the shape of the goal. `rigid`: the shape was
/// decided on a rigid head (a hypothesis, an inductive type, a sort), never on a definition
/// that did not unfold or a metavariable; for [`GoalShape::NoGoals`] the fidelity condition.
pub fn certify_goal_shape(
    shape: GoalShape,
    rigid: bool,
    evidence: GoalEvidence,
) -> Result<Certificate, Limit> {
    let decided = match shape {
        GoalShape::NoGoals => evidence.faithful,
        GoalShape::NoBinder
        | GoalShape::NotInductive
        | GoalShape::UnknownAlternative
        | GoalShape::NotRelation => rigid && evidence.faithful,
    };
    if !decided {
        return Err(Limit::new(
            LimitKind::CouldNotCheck,
            "OxiLean cannot tell whether Lean's tactic fails on this goal",
        ));
    }
    match reading_guard(false) {
        Some(limit) => Err(limit),
        None => Ok(Certificate::new(CertKind::GoalShape)),
    }
}

/// A certificate for a class of message confirmed against Lean's records. `guard`: the
/// condition the class needs, checked by the caller's evidence (for
/// [`ConfirmedClass::CaseTagNotFound`]: the fidelity condition).
pub fn certify_confirmed(class: ConfirmedClass, guard: bool) -> Result<Certificate, Limit> {
    if !guard {
        return Err(Limit::new(
            LimitKind::CouldNotCheck,
            "OxiLean cannot tell whether Lean reports this error here",
        ));
    }
    // The classes that come from Lean's own partial syntax hold whatever follows.
    let reading = matches!(
        class,
        ConfirmedClass::ByCutByComment
            | ConfirmedClass::UnexpectedTactic
            | ConfirmedClass::UnfinishedSequence
    );
    // A scope variable may come from a `variable` command OxiLean did not read (R2).
    let names = class == ConfirmedClass::ScopeVariable;
    match (!reading).then(|| reading_guard(names)).flatten() {
        Some(limit) => Err(limit),
        None => Ok(Certificate::new(CertKind::Confirmed(class))),
    }
}

/// A certificate that the text contains `sorry` (Lean's warning "declaration uses `sorry`").
pub fn certify_written_sorry() -> Certificate {
    Certificate::new(CertKind::WrittenSorry)
}

/// A certificate that Lean says the declaration `name` is already declared: `declared_here`
/// says that an earlier declaration of this file with that name was checked (so Lean has it
/// too).
pub fn certify_duplicate(declared_here: bool) -> Result<Certificate, Limit> {
    if !declared_here {
        return Err(Limit::new(
            LimitKind::CouldNotCheck,
            "OxiLean's environment already has a constant of this name, which Lean may not have",
        ));
    }
    match reading_guard(true) {
        Some(limit) => Err(limit),
        None => Ok(Certificate::new(CertKind::DuplicateName)),
    }
}

/// A certificate without evidence, made only while a planted fault that charges a named
/// outcome to the user is switched on (feature `planted-faults`; the gates must catch it).
pub(crate) fn forged_certificate() -> Option<Certificate> {
    use crate::tactic::trace::faults::{active, TraceFault};
    (active(TraceFault::UnsupportedTermAsFailure) || active(TraceFault::UnsupportedDeclAsError))
        .then(|| Certificate::new(CertKind::Confirmed(ConfirmedClass::PlantedFault)))
}
