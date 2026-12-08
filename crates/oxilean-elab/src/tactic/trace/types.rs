//! The records of a traced tactic run: steps, goal keys, rendered goals.

use oxilean_kernel::Expr;
use oxilean_parse::{ByteRange, Span};
use std::fmt;
use std::time::Duration;

/// The position of a written tactic among the written tactics of its declaration: entry `k` is
/// the index of the ancestor (the tactic itself for the last entry) among the written tactics
/// directly inside its parent, in source order. The tactics directly inside a `·`, `case`,
/// `next`, `first`, `try`, `repeat`, `all_goals`, `any_goals`, parentheses, braces, a
/// `have … := by` block, a `by` block in a term argument and the operands of `<;>` are children.
/// The top-level tactics of the declaration's `by` blocks are numbered across the blocks in
/// source order. This is the `path` of the oracle's `tactic` records.
pub type StepPath = Vec<usize>;

/// Where a goal came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GoalOrigin {
    /// The goal a `by` block starts from (the proof of the term the block stands for). The key's
    /// `step` is the path the block's first tactic has (or would have, for an empty block).
    Block,
    /// A goal created by a run of the written tactic at the key's `step`.
    Step,
    /// A goal created by part `k` of a run of the written tactic at the key's `step` (a state
    /// between the parts Lean shows on their own: after one name of `intro a b c`, after one
    /// rule of `rw [r₁, r₂]`). The goal a run ends with has origin [`GoalOrigin::Step`].
    Part(usize),
}

/// The stable identity of a goal: which run of which step created it, and its position among
/// the goals that run created. It does not depend on any counter, so elaborating the same source
/// twice gives the same keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GoalKey {
    /// The declaration being elaborated (its name as the frontend reports it; `_example_N` for
    /// an `example`).
    pub decl: String,
    /// The written path of the step (see [`GoalOrigin`]).
    pub step: StepPath,
    /// The run of that step (0 for its first run in the declaration).
    pub run: usize,
    /// The position among the goals the run created.
    pub index: usize,
    /// Block entry or step result.
    pub origin: GoalOrigin,
}

impl fmt::Display for GoalKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path: Vec<String> = self.step.iter().map(|i| i.to_string()).collect();
        let origin = match self.origin {
            GoalOrigin::Block => "^".to_string(),
            GoalOrigin::Step => String::new(),
            GoalOrigin::Part(k) => format!("~{k}"),
        };
        write!(
            f,
            "{}@{}{}#{}/{}",
            self.decl,
            path.join("."),
            origin,
            self.run,
            self.index
        )
    }
}

/// One hypothesis line of a rendered goal: consecutive hypotheses with the same type share a
/// line (`p q r : Prop`), as Lean prints them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HypView {
    /// The names, in order (inaccessible names end in `✝`, with Lean's superscript numbering).
    pub names: Vec<String>,
    /// The type, printed.
    pub ty: String,
    /// The value of a `let` hypothesis, printed.
    pub value: Option<String>,
}

/// A goal as the infoview shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalView {
    /// The goal's key (see [`GoalKey`]).
    pub key: GoalKey,
    /// The key of the goal this one came from, if any.
    pub parent: Option<GoalKey>,
    /// The case tag (`left`, `right.left`, `inl`, `succ`, `refine_1`), or `None`.
    pub user_name: Option<String>,
    /// The hypothesis names in display order (inaccessible ones with `✝`).
    pub hyp_names: Vec<String>,
    /// The hypothesis lines.
    pub hyps: Vec<HypView>,
    /// The type of each hypothesis (parallel to [`GoalView::hyp_names`]), as a kernel term.
    pub hyp_types: Vec<Expr>,
    /// The free variable of each hypothesis (parallel to [`GoalView::hyp_names`]), when it has
    /// one: the same variable from step to step while the hypothesis stays.
    pub hyp_fvars: Vec<Option<oxilean_kernel::FVarId>>,
    /// The target, printed.
    pub target: String,
    /// The target as a kernel term (free variables are the hypotheses' variables).
    pub target_expr: Expr,
    /// The whole goal as Lean's `$/lean/plainGoal` prints one: `case tag` (when tagged), one line
    /// per hypothesis group, then `⊢ target`.
    pub pretty: String,
    /// Whether the printed target is spelled as Lean spells it by construction: it is built only
    /// from local names, `→`, `∧`, `∨`, `↔`, `¬`, `True`, `False` and `=` between local names
    /// (see [`super::render::printers_agree`]). Other targets may differ in notation.
    pub printers_agree: bool,
}

/// What kind of step a record is. Each kind stands for one kind of node of Lean's info tree
/// (`TacticInfo`); a step of a kind other than [`StepKind::Tactic`] and [`StepKind::Block`] is
/// never counted as a run of a written tactic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// A whole `by` block (Lean's `byTactic` node): goals before and after the block. It owns
    /// the "unsolved goals" error of the block. Its only child is the block's
    /// [`StepKind::ByToken`] step. The block of a tactic `have h : t := by tacs` has no node of
    /// its own in Lean (the `have` macro moves the tactics out of the term): that block step is
    /// not canonical ([`TraceStep::canonical`]).
    Block,
    /// The `by` keyword of a block (Lean's node on the `by` token: under `byTactic`, or the
    /// `with_annotate_state` node of `have … := by`): before, the block's goals; after, the goals
    /// its tactics left. The block's tactics are its children.
    ByToken,
    /// A run of a written tactic.
    Tactic,
    /// The `·` token of a bullet (Lean's `cdotTk` node): before, all goals; after, only the
    /// focused goal. A child of the bullet's step, beside the bullet's tactics.
    FocusDot,
    /// The `case tag =>` / `next … =>` header (Lean's node on `case … =>`): its range is the
    /// header; before, the selected goal without its tag; after, the goals its body left. The
    /// body's tactics are its children.
    CaseHeader,
    /// The header `| ctor x y =>` of an alternative of `cases` / `induction` (Lean's node on the
    /// alternative's left-hand side and `=>`, in `evalAlt`): before, the alternative's goal;
    /// after, the goals its right-hand side left. The right-hand side's tactics are its children.
    AltHeader,
    /// A part of a written tactic that Lean shows on its own (`withTacticInfoContext` on a piece
    /// of the tactic's syntax): one name of `intro a b c` (the first together with the keyword),
    /// one rule of `rw [r₁, r₂]` / `rewrite [...]` with the comma after it, the `rewrite [`
    /// head of a written `rewrite`, the closing `]` of `rw` (its `rfl`), the head
    /// `cases h with` / `induction n with` of a tactic with alternatives (its alternatives are
    /// its children). [`TraceStep::part`] is its index among the parts of its run.
    Part,
    /// A separator token of a tactic sequence (Lean's node on `;`, and on the `<;>` of
    /// `t₁ <;> t₂`): before and after, the goals after the tactic before it.
    Separator,
}

/// Why a step failed, and who it is charged to (see [`crate::verdict`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepErrorKind {
    /// The tactic ran and failed, and Lean's tactic fails here too (the certificate says why
    /// that is certain): `exact hp` on a goal of a distinct type, `intro` on a target with no
    /// binder.
    Failed(crate::verdict::Certificate),
    /// OxiLean does not implement the tactic: the named outcome `unsupported tactic: <name>`.
    Unsupported(String),
    /// Goals were left where the step must close them (at the end of a `by` block, a `·`
    /// bullet, a `case` / `next` body or a `cases` alternative), and Lean has them too.
    UnsolvedGoals(crate::verdict::Certificate),
    /// OxiLean ran the tactic, its check failed, and no certificate exists: the named outcome
    /// "OxiLean could not check this step". The sequence stops; the user's text may be right.
    NotChecked(crate::verdict::Limit),
}

impl StepErrorKind {
    /// Who the failure is charged to.
    pub fn blame(&self) -> crate::verdict::Blame {
        match self {
            StepErrorKind::Failed(c) | StepErrorKind::UnsolvedGoals(c) => {
                crate::verdict::Blame::User(c.clone())
            }
            StepErrorKind::Unsupported(name) => {
                crate::verdict::Blame::Limit(crate::verdict::Limit::new(
                    crate::verdict::LimitKind::UnsupportedTactic,
                    name.clone(),
                ))
            }
            StepErrorKind::NotChecked(l) => crate::verdict::Blame::Limit(l.clone()),
        }
    }
    /// Whether the step is a named outcome (OxiLean's limit, not the user's error).
    pub fn is_named_outcome(&self) -> bool {
        matches!(
            self,
            StepErrorKind::Unsupported(_) | StepErrorKind::NotChecked(_)
        )
    }
    /// Whether the step left goals unsolved (certified).
    pub fn is_unsolved_goals(&self) -> bool {
        matches!(self, StepErrorKind::UnsolvedGoals(_))
    }
}

/// The error of a failed step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepError {
    /// What failed.
    pub kind: StepErrorKind,
    /// The message, as the diagnostic shows it.
    pub message: String,
    /// Whether the error is reported (Lean logs it as a message). Failures inside a backtracking
    /// combinator (`first`, `try`, `repeat`, `any_goals`) are caught and not reported; a failure
    /// that reaches a `by` block, a `·`, a `case` / `next` body or a `cases` alternative is.
    pub reported: bool,
    /// Where the error is (character span), when it is not the step itself: the term inside
    /// the tactic whose elaboration failed (the argument of `exact` / `apply` / `refine`, the
    /// value of `have`, a rule of `rw`, a lemma of `simp`), as Lean reports it.
    pub at: Option<Span>,
}

/// One step of a traced run.
#[derive(Clone, Debug)]
pub struct TraceStep {
    /// Dense per declaration, in the order the steps started (a pre-order of the step tree).
    pub id: usize,
    /// The enclosing step, or `None` for a top-level block.
    pub parent: Option<usize>,
    /// What the step is.
    pub kind: StepKind,
    /// The written path of the tactic ([`StepKind::Tactic`], and the token steps of a written
    /// tactic); for a block, the path its first tactic has (its entry path); `None` for a step
    /// outside the declaration's written tactics.
    pub path: Option<StepPath>,
    /// Which run of the written tactic this is (0 for the first), counted per declaration.
    pub run: usize,
    /// The tactic name (`exact`, `·`, `case`, `<;>`, `first`, …; `by` for a block).
    pub name: String,
    /// The source text of the step.
    pub text: String,
    /// The span (character offsets into the source).
    pub span: Span,
    /// The span in UTF-8 bytes, when the parser had the source text.
    pub bytes: Option<ByteRange>,
    /// The key of the focused (first) goal before the step.
    pub focus_before: Option<GoalKey>,
    /// Every goal before the step.
    pub goals_before: Vec<GoalView>,
    /// Every goal after the step. After a failure: the goals at the point of failure (for a
    /// failing leaf tactic, its goals before).
    pub goals_after: Vec<GoalView>,
    /// The failure, if the step failed.
    pub error: Option<StepError>,
    /// The time the step took, when it was measured: only while recording with timing on
    /// (`FrontendOptions::timing`), and never on `wasm32` (no clock there, see
    /// `frontend::timing`).
    pub elapsed: Option<Duration>,
    /// Whether Lean's node for the step has a canonical source range (Lean's `Info.pos?`): the
    /// infoview's cursor rule looks only at canonical steps and passes through the others. Every
    /// step is canonical except the block of a tactic `have h : t := by tacs` (see
    /// [`StepKind::Block`]).
    pub canonical: bool,
    /// For a [`StepKind::Part`] step, its index among the parts of its run (the goals it creates
    /// have origin [`GoalOrigin::Part`] with this index); `None` for the other kinds.
    pub part: Option<usize>,
    /// The goals admitted while this step was the innermost open step: by Lean's error recovery
    /// (`closeUsingOrAdmit` at a `by` block, a `·`, a `case` / `next` body or an alternative;
    /// `evalAllGoals`; a broken bracketed sequence) or by the user's `sorry` / `admit`. A goal
    /// gone from a step's goals is admitted, not closed, when it or a goal descending from it
    /// was admitted inside the step.
    pub admitted: Vec<Admission>,
}

/// A goal admitted without a proof (see [`TraceStep::admitted`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admission {
    /// The admitted goal.
    pub key: GoalKey,
    /// Why: the user's `sorry` / `admit`, or Lean's recovery after an error (or after goals
    /// were left unsolved).
    pub by: AdmissionCause,
}

/// Why a goal was admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdmissionCause {
    /// Lean's error recovery: the proof of the goal failed, or left goals, and the error was
    /// reported; the goal is admitted so that the enclosing sequence goes on.
    Error,
    /// The user's `sorry` / `admit` tactic.
    Sorry,
}

impl TraceStep {
    /// Whether the step owns a reported error (Lean's `error` flag of a step or written tactic).
    pub fn reported_error(&self) -> bool {
        self.error.as_ref().is_some_and(|e| e.reported)
    }
    /// The unsupported tactic's name, when the step is the named outcome
    /// `unsupported tactic: <name>`.
    pub fn unsupported(&self) -> Option<&str> {
        match &self.error {
            Some(StepError {
                kind: StepErrorKind::Unsupported(name),
                ..
            }) => Some(name),
            _ => None,
        }
    }
}

/// The traced tactic runs of one declaration.
#[derive(Clone, Debug, Default)]
pub struct DeclTrace {
    /// The declaration name used in the goal keys.
    pub decl: String,
    /// Every step, in start order; the tree is given by [`TraceStep::parent`].
    pub steps: Vec<TraceStep>,
}

impl DeclTrace {
    /// For every step, whether its goals after are unknown: OxiLean did not run the step (a
    /// named outcome: an unsupported tactic, a step it could not check) or the step failed with
    /// a reported error (and its last part, where it stopped), or the failure of such a step
    /// stopped it (its sequence, the `try` /
    /// `first` around it, its `by` keyword and block), up to the recovery point that admits the
    /// goal and goes on with known goals: a `·` bullet, a `case` / `next`, a `cases`
    /// alternative, the step holding a nested `by` block. The display shows no goals after such a
    /// step and at the steps after it that did not run ("step not run: no goal is shown"; S2-04
    /// of round 3, the orchestrator's decision). Lean's own infoview shows the goals before a
    /// failed tactic as its goals after (its error recovery); OxiLean does not claim them.
    /// An "unsolved goals" error is no stop: every tactic before it ran.
    pub fn after_not_run(&self) -> Vec<bool> {
        let n = self.steps.len();
        let mut marked = vec![false; n];
        let has_focus_dot = |id: usize| {
            self.steps
                .iter()
                .any(|s| s.parent == Some(id) && s.kind == StepKind::FocusDot)
        };
        for s in &self.steps {
            let stopped = s.error.as_ref().is_some_and(|e| {
                e.kind.is_named_outcome() || (e.reported && !e.kind.is_unsolved_goals())
            });
            if !stopped || s.id >= n {
                continue;
            }
            let mut child = s.id;
            marked[child] = true;
            // The part of the step where it stopped (its last part: `intro h` failing has the one
            // part `intro h`, whose goals after are the step's).
            if let Some(last) = self
                .steps
                .iter()
                .filter(|c| c.parent == Some(s.id) && c.kind == StepKind::Part && c.id < n)
                .map(|c| c.id)
                .max()
            {
                marked[last] = true;
            }
            while let Some(parent) = self.steps[child].parent.filter(|&p| p < n) {
                let boundary = matches!(
                    self.steps[child].kind,
                    StepKind::Block | StepKind::CaseHeader | StepKind::AltHeader
                ) || has_focus_dot(parent);
                if boundary || marked[parent] {
                    break;
                }
                marked[parent] = true;
                child = parent;
            }
        }
        // The `by` token of a block shows the goals the block ends with: not known either when
        // the block stopped.
        for s in &self.steps {
            if s.kind == StepKind::ByToken
                && s.parent.is_some_and(|p| p < n && marked[p])
                && s.id < n
            {
                marked[s.id] = true;
            }
        }
        marked
    }

    /// The steps whose parent is `parent` (`None`: the top-level blocks).
    pub fn children(&self, parent: Option<usize>) -> impl Iterator<Item = &TraceStep> {
        self.steps.iter().filter(move |s| s.parent == parent)
    }
    /// The runs of the written tactic at `path`, in order.
    pub fn runs_of<'a>(&'a self, path: &'a [usize]) -> impl Iterator<Item = &'a TraceStep> {
        self.steps
            .iter()
            .filter(move |s| s.kind == StepKind::Tactic && s.path.as_deref() == Some(path))
    }
    /// The reported errors, in step order.
    pub fn reported_errors(&self) -> impl Iterator<Item = (&TraceStep, &StepError)> {
        self.steps
            .iter()
            .filter_map(|s| s.error.as_ref().filter(|e| e.reported).map(|e| (s, e)))
    }
}
