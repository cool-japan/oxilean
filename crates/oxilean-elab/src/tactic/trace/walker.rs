//! The traced evaluator: runs the tactic tree of a `by` block step by step.
//!
//! The walker owns every combinator (`;` sequences, `<;>`, `·`, `case`, `next`, `first`, `try`,
//! `repeat`, `all_goals`, `any_goals`, parentheses, braces) and hands only ordinary tactic calls
//! to the leaf dispatcher ([`super::leaf`]). The string entry [`crate::tactic::eval_tactic`]
//! sends its combinator texts here too, so there is one implementation of each combinator.
//!
//! Failures follow Lean (checked against the oracle records):
//! - a failing tactic keeps its goals (its goals after are its goals before) and stops the rest
//!   of its sequence: the later tactics have no step;
//! - the failure travels up to the nearest recovery point: a `by` block, a `·` bullet, a
//!   `case` / `next` body or a `cases` alternative. There it is reported (owned by the innermost
//!   failing step) and the focused goal is admitted, so the enclosing sequence goes on;
//! - inside a backtracking combinator (`first`, `try`, `repeat`, `any_goals`, the operand of
//!   `all_goals` in non-recovering mode) a failure is caught and not reported: the steps of the
//!   failed attempt stay, with their goals after equal to their goals before;
//! - goals left at the end of a `by` block, a bullet or a `case` body are an "unsolved goals"
//!   error owned by that step; a block that failed does not also report unsolved goals;
//! - an unknown tactic is the named outcome `unsupported tactic: <name>` and behaves like a
//!   failure (its goals stay, the rest of its sequence does not run); so does a tactic whose
//!   term needs a construct OxiLean does not elaborate yet (the missing elaborator core, a
//!   constant of Lean's library, see `crate::elaborate::missing_core`): the step is the named
//!   outcome with the sentence that names the construct.

use super::faults::{self, TraceFault};
use super::lineage::{assign_keys, KeySource};
use super::recorder::{self, StepStart};
use super::render::render_goal;
use super::term::TermElab;
use super::types::{
    AdmissionCause, GoalKey, GoalOrigin, GoalView, StepError, StepErrorKind, StepKind, StepPath,
};
use crate::frontend::timing::Stopwatch;
use crate::tactic::{Goal, TacticError, TacticState};
use crate::verdict::{
    certify_confirmed, certify_goal_shape, certify_goals_remain, ConfirmedClass, GoalEvidence,
    GoalShape, Limit, LimitKind,
};
use oxilean_kernel::Environment;
use oxilean_parse::{
    ByteRange, Located, SeqKind, Span, TacticBlock, TacticKind, TacticNode, TacticSeq,
};

/// Lean's message for a `by` whose sequence is cut by a block comment that never ends
/// ([`SeqKind::Missing`]; real Lean v4.37.0-rc1, `tui-r3-parse-work/p4c/c2*.lean`).
pub const BY_NOT_ELABORATED: &str = "elaboration function for `by` has not been implemented\n  \
     failed to pretty print term (use 'set_option pp.rawOnError true' for raw representation)";

/// A failure travelling up the tactic tree.
#[derive(Clone)]
pub struct Fail {
    /// The message.
    pub message: String,
    /// What failed.
    pub kind: StepErrorKind,
    /// The innermost step that failed (the owner of the message), when steps are recorded.
    pub owner: Option<usize>,
    /// Whether the failure was reported already (it is not reported twice).
    pub reported: bool,
    /// The goals at the point of failure.
    pub state: TacticState,
    /// Where the error is when it is a term inside the tactic ([`StepError::at`]).
    pub at: Option<Span>,
    /// Lean's `throwAbortTactic`: `rw` stops when a rule's term failed to elaborate (Lean's
    /// `elabRewrite`, a term with a synthetic sorry). A recovery point (`·`, `case`, an
    /// alternative) admits the goal silently, as Lean's `closeUsingOrAdmit` does; a `by` block
    /// reached by it reports its goals left as "unsolved goals" (Lean's `Tactic.run` catches the
    /// abort and returns the unsolved goals), after the term's own error.
    pub abort: bool,
    /// Set with `abort` by `all_goals`: a run before the last one succeeded and left goals that
    /// the abort drops (Lean's `Tactic.run` returns only the goals of the last run), and the
    /// last run failed. When the abort reaches the `by` block, Lean's kernel then rejects the
    /// declaration ("declaration has metavariables") and does not add it (measured: fixture
    /// `r3j_aborted_runs`; a `·` around the `all_goals` admits its goal and nothing is rejected).
    pub orphaned: bool,
}

impl std::fmt::Debug for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fail")
            .field("message", &self.message)
            .field("kind", &self.kind)
            .field("owner", &self.owner)
            .field("reported", &self.reported)
            .field("goals", &self.state.goals.len())
            .finish()
    }
}

impl std::fmt::Debug for BlockOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlockOutcome")
            .field("goals", &self.state.goals.len())
            .field("solved", &self.solved)
            .field("fail", &self.fail)
            .finish()
    }
}

/// The recorded step a leaf tactic runs as.
#[derive(Clone, Debug)]
pub struct StepCtx {
    /// The step id.
    pub id: usize,
    /// The run of its written tactic.
    pub run: usize,
    /// Its written path.
    pub path: Option<StepPath>,
}

/// How a `by` block ended.
#[derive(Clone)]
pub struct BlockOutcome {
    /// The goals at the end (the goals at the failure, when it failed).
    pub state: TacticState,
    /// Every goal was closed and nothing failed.
    pub solved: bool,
    /// The failure that ended the block, if one did.
    pub fail: Option<Fail>,
}

/// The traced evaluator of one block (and the blocks nested in it).
pub struct Walker<'a, 'e> {
    /// The environment.
    pub env: &'e Environment,
    /// The term elaborator.
    pub elab: &'a mut dyn TermElab,
    /// Lean's `recover` flag: failures are reported and recovered at the recovery points.
    pub recover: bool,
    /// Lean's `errToSorry` for the terms of tactics (`Tactic.runTermElab`: on exactly when
    /// `recover` is, but `any_goals` keeps it while it catches tactic failures itself): a term
    /// that fails to elaborate is reported at the term and stands as `sorry`, so `exact` /
    /// `apply` / `refine` close the goal and the tactics after it run (GK-B03/B04).
    pub err_to_sorry: bool,
    /// The declaration (for goal keys).
    pub decl: String,
    /// Whether steps are recorded (a recorder is installed).
    pub record: bool,
    /// The failures this walker reported ([`Walker::report`]).
    reported: std::cell::Cell<usize>,
    /// Of them, the named outcomes "unsupported" ([`StepErrorKind::Unsupported`]).
    reported_unsupported: std::cell::Cell<usize>,
    /// Set when an abort with dropped goals ([`Fail::orphaned`]) reached a `by` block.
    orphaned_abort: std::cell::Cell<bool>,
    /// Set by a leaf tactic that ran in parts ([`Walker::close_part`]): the parts gave the goals
    /// they created their keys, so the run's result is not keyed again.
    pub(super) keyed_by_parts: bool,
    /// Set when a tactic outside [`crate::verdict::TACTIC_FIDELITY`] ran (or `rw` left an
    /// equation, which Lean's `rw` may close with `rfl`): from then on OxiLean's goals may
    /// differ from Lean's, so no certificate about goals is given.
    unfaithful: std::cell::Cell<bool>,
}

/// A step opened by the walker and not closed yet.
pub struct OpenStep {
    /// The step id (`None` when not recording).
    pub id: Option<usize>,
    t0: Stopwatch,
}

/// A state with `goals` and the rest of `base` (solved names, certificate).
pub fn with_goals(base: &TacticState, goals: Vec<Goal>) -> TacticState {
    let mut s = base.clone();
    s.goals = goals;
    s
}

impl<'a, 'e> Walker<'a, 'e> {
    /// A walker for declaration `decl`; it records steps when a recorder is installed.
    pub fn new(env: &'e Environment, elab: &'a mut dyn TermElab, decl: String) -> Self {
        Self {
            env,
            elab,
            recover: true,
            err_to_sorry: true,
            decl,
            record: recorder::is_active(),
            reported: std::cell::Cell::new(0),
            reported_unsupported: std::cell::Cell::new(0),
            orphaned_abort: std::cell::Cell::new(false),
            keyed_by_parts: false,
            unfaithful: std::cell::Cell::new(false),
        }
    }

    /// The rendered goals (empty when not recording).
    pub fn views(&self, goals: &[Goal]) -> Vec<GoalView> {
        if self.record {
            goals.iter().map(|g| render_goal(self.env, g)).collect()
        } else {
            Vec::new()
        }
    }

    /// Opens a step of `kind` at `path`, written `(name, text)` at `(span, bytes)`, on `goals`.
    fn open(
        &self,
        kind: StepKind,
        path: Option<StepPath>,
        (name, text): (&str, &str),
        (span, bytes): (&Span, Option<ByteRange>),
        goals: &[Goal],
    ) -> Option<(usize, usize)> {
        self.open_part_step(kind, path, (name, text), (span, bytes), goals, None)
    }

    fn open_part_step(
        &self,
        kind: StepKind,
        path: Option<StepPath>,
        (name, text): (&str, &str),
        (span, bytes): (&Span, Option<ByteRange>),
        goals: &[Goal],
        part: Option<usize>,
    ) -> Option<(usize, usize)> {
        if !self.record {
            return None;
        }
        recorder::open_step(StepStart {
            kind,
            path,
            name: name.to_string(),
            text: text.to_string(),
            span: span.clone(),
            bytes,
            goals_before: self.views(goals),
            canonical: true,
            part,
        })
    }

    /// Opens a step of `kind` that belongs to the run `step` of a written tactic (a header or
    /// a part), at the character span `span`, with the source text `text`, on `goals`.
    pub(super) fn open_within(
        &self,
        step: Option<&StepCtx>,
        kind: StepKind,
        (name, text): (&str, &str),
        span: &Span,
        goals: &[Goal],
        part: Option<usize>,
    ) -> OpenStep {
        let t0 = Stopwatch::start(self.timing());
        let id = step.and_then(|step| {
            self.open_part_step(
                kind,
                step.path.clone(),
                (name, text),
                (span, None),
                goals,
                part,
            )
        });
        OpenStep {
            id: id.map(|(id, _)| id),
            t0,
        }
    }

    /// Closes `open` with the goals `goals` after it.
    pub(super) fn close_open(&self, open: OpenStep, goals: &[Goal]) {
        self.close(open.id, goals, None, open.t0);
    }

    /// Closes part `index` of the run `step`: the goals of `after` that are not goals of
    /// `before` get keys of origin [`GoalOrigin::Part`] (see [`assign_keys`]), and the run's
    /// result is not keyed again ([`Walker::keyed_by_parts`]).
    pub(super) fn close_part(
        &mut self,
        step: Option<&StepCtx>,
        open: OpenStep,
        before: &[Goal],
        after: &mut [Goal],
        index: usize,
    ) {
        if let Some(StepCtx {
            path: Some(path),
            run,
            ..
        }) = step
        {
            assign_keys(
                before,
                after,
                &KeySource {
                    decl: self.decl.clone(),
                    step: path.clone(),
                    run: *run,
                    origin: GoalOrigin::Part(index),
                },
            );
            self.keyed_by_parts = true;
        }
        self.close(open.id, after, None, open.t0);
    }

    /// Whether step times are measured: while recording with timing on.
    fn timing(&self) -> bool {
        self.record && (recorder::timing() || faults::active(TraceFault::TimingIgnoresOption))
    }

    /// A separator step for `token` (one of `;`, `<;>`) when the source has it right after the
    /// character offset `from` and before `limit`; its goals are `goals`.
    fn separator(&self, from: usize, limit: usize, token: &str, goals: &[Goal]) {
        if !self.record {
            return;
        }
        let Some(span) = recorder::token_after(from, limit, &[token]) else {
            return;
        };
        let t0 = Stopwatch::start(self.timing());
        let id = self.open(
            StepKind::Separator,
            None,
            (token, token),
            (&span, None),
            goals,
        );
        self.close(id.map(|(id, _)| id), goals, None, t0);
    }

    fn close(&self, id: Option<usize>, goals: &[Goal], error: Option<StepError>, t0: Stopwatch) {
        if let Some(id) = id {
            recorder::close_step(id, self.views(goals), error, t0.elapsed());
        }
    }

    /// The number of failures this walker reported (each one a message in Lean).
    pub fn reported_errors(&self) -> usize {
        self.reported.get()
    }

    /// Whether an abort of `all_goals` reached a `by` block after an earlier run had left goals
    /// that nothing assigns ([`Fail::orphaned`]): Lean does not add the declaration.
    pub fn orphaned_abort(&self) -> bool {
        self.orphaned_abort.get()
    }

    /// Of [`Walker::reported_errors`], the named outcomes "unsupported".
    pub fn reported_unsupported(&self) -> usize {
        self.reported_unsupported.get()
    }

    /// Reports `fail` (once): its owner's error becomes a reported message.
    pub fn report(&self, fail: &mut Fail) {
        if fail.reported {
            return;
        }
        fail.reported = true;
        self.reported.set(self.reported.get() + 1);
        if fail.kind.is_named_outcome() {
            self.reported_unsupported
                .set(self.reported_unsupported.get() + 1);
        }
        if let Some(owner) = fail.owner {
            recorder::report(
                owner,
                StepError {
                    kind: fail.kind.clone(),
                    message: fail.message.clone(),
                    reported: true,
                    at: fail.at.clone(),
                },
            );
        }
    }

    /// A failure of step `owner` on `state`.
    pub fn fail(
        &self,
        owner: Option<usize>,
        kind: StepErrorKind,
        message: String,
        state: TacticState,
    ) -> Fail {
        // The surface text of a step OxiLean could not check (the design's
        // `verdict::present`): the step's own message is what the infoview prints.
        let message = match &kind {
            StepErrorKind::NotChecked(limit)
                if matches!(
                    limit.kind,
                    crate::verdict::LimitKind::CouldNotCheck
                        | crate::verdict::LimitKind::KernelRejected
                        | crate::verdict::LimitKind::UnreadContext
                ) && !message.starts_with("OxiLean ") =>
            {
                crate::verdict::step_not_checked(&message)
            }
            _ => message,
        };
        Fail {
            message,
            kind,
            owner,
            reported: false,
            state,
            at: None,
            abort: false,
            orphaned: false,
        }
    }

    /// Whether every tactic that ran so far is on the fidelity table
    /// ([`crate::verdict::TACTIC_FIDELITY`]): OxiLean's goals are Lean's.
    pub fn faithful(&self) -> bool {
        !self.unfaithful.get()
    }

    /// Notes that the tactic `name` ran and left `after`: a tactic off the fidelity table, or a
    /// `rw` that closed its goal or left an equation (Lean's `rw` tries `rfl` with its own
    /// rules), makes the goals from here on OxiLean's alone.
    pub(super) fn note_ran(&self, name: &str, before: &TacticState, after: &TacticState) {
        if !crate::verdict::TACTIC_FIDELITY.contains(&name) {
            self.unfaithful.set(true);
            return;
        }
        if matches!(name, "rw" | "rewrite") {
            let closed = after.goals.len() < before.goals.len();
            let equation = after
                .goals
                .first()
                .is_some_and(|g| is_equation_like(&g.target));
            if closed || equation {
                self.unfaithful.set(true);
            }
        }
    }

    /// The evidence about `goals` for a certificate: fidelity, and whether every goal is a
    /// proposition without a metavariable.
    pub fn goal_evidence(&self, goals: &[Goal]) -> GoalEvidence {
        let propositions = goals.iter().all(|g| {
            if crate::elaborate::binders::has_unsolved_meta(&g.target) {
                return false;
            }
            let mut tc = super::term::goal_checker(self.env, g, &[]);
            match tc.infer_type(&g.target) {
                Ok(ty) => matches!(tc.whnf(&ty), oxilean_kernel::Expr::Sort(l) if l.is_zero()),
                Err(_) => false,
            }
        });
        GoalEvidence {
            faithful: self.faithful(),
            propositions,
        }
    }

    /// The failure "unsolved goals" of step `owner` with the goals of `state` left: certified
    /// when every tactic that ran is on the fidelity table and every goal left is a proposition
    /// (Lean has the same goals left), else the named outcome.
    pub fn unsolved(&self, owner: Option<usize>, state: TacticState) -> Fail {
        let message = unsolved_message(self.env, &state.goals);
        let kind = match certify_goals_remain(self.goal_evidence(&state.goals)) {
            Ok(cert) => StepErrorKind::UnsolvedGoals(cert),
            Err(limit) => {
                let goals = message.strip_prefix("unsolved goals\n").unwrap_or(&message);
                StepErrorKind::NotChecked(Limit::new(
                    limit.kind,
                    format!("{}; OxiLean's goals left:\n{goals}", limit.what),
                ))
            }
        };
        let shown = match &kind {
            StepErrorKind::NotChecked(l) => l.what.clone(),
            _ => message,
        };
        self.fail(owner, kind, shown, state)
    }

    /// The kind of a failure on the shape of the goal (see [`certify_goal_shape`]).
    pub fn goal_shape(&self, shape: GoalShape) -> StepErrorKind {
        let evidence = GoalEvidence {
            faithful: self.faithful(),
            propositions: true,
        };
        match certify_goal_shape(shape, true, evidence) {
            Ok(cert) => StepErrorKind::Failed(cert),
            Err(limit) => StepErrorKind::NotChecked(limit),
        }
    }

    /// The failure of a leaf tactic on the shape of `goal` with Lean's `message`: certified when
    /// `subject` (the goal's target or a hypothesis type the tactic needs to be of a shape) has
    /// a rigid head in weak head normal form and every tactic so far is faithful (see
    /// [`certify_goal_shape`]); else the step is not checked.
    pub(super) fn shape_failure(
        &self,
        shape: GoalShape,
        goal: &Goal,
        subject: &oxilean_kernel::Expr,
        message: String,
    ) -> LeafError {
        let reduced = super::term::whnf(self.env, goal, subject);
        // A binder (or a `let`) after reduction is what `intro` introduces: never certain.
        let binder = matches!(
            reduced,
            oxilean_kernel::Expr::Pi(..) | oxilean_kernel::Expr::Let(..)
        );
        let rigid = rigid_head(self.env, &reduced) && !(shape == GoalShape::NoBinder && binder);
        let evidence = GoalEvidence {
            faithful: self.faithful(),
            propositions: true,
        };
        match certify_goal_shape(shape, rigid, evidence) {
            Ok(cert) => LeafError::User(crate::verdict::UserError {
                cert,
                message,
                subject: None,
            }),
            Err(_) => LeafError::Tactic(TacticError::InvalidArg(message)),
        }
    }

    /// The kind of a failure of a confirmed class (see [`certify_confirmed`]).
    pub fn confirmed(&self, class: ConfirmedClass, guard: bool) -> StepErrorKind {
        match certify_confirmed(class, guard) {
            Ok(cert) => StepErrorKind::Failed(cert),
            Err(limit) => StepErrorKind::NotChecked(limit),
        }
    }

    /// Whether failures are recovered at the recovery points (Lean's `recover`, and no planted
    /// fault that stops the trace).
    pub fn recovering(&self) -> bool {
        self.recover && !faults::active(TraceFault::FailureStopsTrace)
    }

    /// Runs `block` from `state` as a `by` block: its own step, its tactics, and the report of
    /// its failure or of the goals it leaves. `parent` is the goal the block's goal came from.
    pub fn run_block(
        &mut self,
        mut state: TacticState,
        block: &TacticBlock,
        parent: Option<GoalKey>,
    ) -> BlockOutcome {
        let t0 = Stopwatch::start(self.timing());
        let entry = if self.record {
            recorder::block_entry(&block.span)
        } else {
            None
        };
        let opened = self.open(
            StepKind::Block,
            entry.clone(),
            ("by", &block.text),
            (&block.span, block.bytes),
            &[],
        );
        if let Some((id, run)) = opened {
            let source = KeySource {
                decl: self.decl.clone(),
                step: entry.unwrap_or_default(),
                run,
                origin: GoalOrigin::Block,
            };
            for (i, goal) in state.goals.iter_mut().enumerate() {
                if goal.key.is_none() {
                    goal.key = Some(source.key(i));
                    goal.parent = parent.clone();
                }
            }
            recorder::set_goals_before(id, self.views(&state.goals));
        }
        let id = opened.map(|(id, _)| id);
        // The block's goals: admitted by the block when its tactics fail or leave goals.
        let block_goals: Vec<Option<GoalKey>> = state.goals.iter().map(|g| g.key.clone()).collect();
        let admit_block = || {
            for key in &block_goals {
                recorder::admit_goal(key.clone(), AdmissionCause::Error);
            }
        };
        // The `by` token: Lean's node on it holds the block's tactics.
        let by_token = if self.record {
            let mut span = block.span.clone();
            span.end = (span.start + 2).min(span.end);
            let t1 = Stopwatch::start(self.timing());
            let open = self.open(
                StepKind::ByToken,
                entry_path(id),
                ("by", "by"),
                (
                    &span,
                    block.bytes.map(|b| ByteRange {
                        start: b.start,
                        end: (b.start + 2).min(b.end),
                    }),
                ),
                &state.goals,
            );
            Some(OpenStep {
                id: open.map(|(id, _)| id),
                t0: t1,
            })
        } else {
            None
        };
        let result = if block.seq.kind == SeqKind::Missing {
            // Lean's partial syntax is the `by` atom alone (`SeqKind::Missing`).
            let kind = self.confirmed(ConfirmedClass::ByCutByComment, true);
            let mut fail = self.fail(id, kind, BY_NOT_ELABORATED.into(), state);
            fail.at = Some(block.seq.span.clone());
            Err(fail)
        } else {
            self.run_seq(state, &block.seq)
        };
        if let Some(open) = by_token {
            let goals = match &result {
                Ok(s) => s.goals.clone(),
                Err(f) => f.state.goals.clone(),
            };
            self.close_open(open, &goals);
        }
        let outcome = match result {
            Err(mut fail) => {
                if self.recover {
                    self.report(&mut fail);
                    admit_block();
                    if fail.abort && fail.orphaned {
                        self.orphaned_abort.set(true);
                    }
                    if fail.abort
                        && !fail.state.goals.is_empty()
                        && !faults::active(TraceFault::AbortWithoutUnsolvedGoals)
                    {
                        let mut unsolved = self.unsolved(id, fail.state.clone());
                        self.report(&mut unsolved);
                    }
                }
                BlockOutcome {
                    state: fail.state.clone(),
                    solved: false,
                    fail: Some(fail),
                }
            }
            Ok(s) if !s.is_complete() => {
                let mut fail = self.unsolved(id, s.clone());
                if self.recover {
                    self.report(&mut fail);
                    admit_block();
                } else if let Some(id) = id {
                    recorder::report_unreported(id, &fail);
                }
                BlockOutcome {
                    state: s,
                    solved: false,
                    fail: Some(fail),
                }
            }
            Ok(s) => BlockOutcome {
                state: s,
                solved: true,
                fail: None,
            },
        };
        self.close(id, &outcome.state.goals, None, t0);
        outcome
    }

    /// Runs the tactics of `seq` one after the other; the first failure stops the sequence. A
    /// `;` after a tactic is a separator step (Lean's `saveTacticInfoForToken` on it).
    pub fn run_seq(&mut self, state: TacticState, seq: &TacticSeq) -> Result<TacticState, Fail> {
        if seq.kind == SeqKind::Unfinished {
            return self.run_unfinished(state, seq);
        }
        let mut cur = state;
        for (k, item) in seq.items.iter().enumerate() {
            cur = self.run_node(cur, item)?;
            let limit = seq
                .items
                .get(k + 1)
                .map_or(seq.span.end, |next| next.span.start);
            self.separator(item.span.end, limit, ";", &cur.goals);
        }
        Ok(cur)
    }

    /// A sequence cut by a block comment that never ends ([`SeqKind::Unfinished`]): Lean's broken
    /// `tacticSeqBracketed` runs no tactic. Its `closeUsingOrAdmit` (`evalTacticSeqBracketed`,
    /// with the ref of the missing `}`, so the error is at the sequence) reports the main goal as
    /// "unsolved goals" and admits it; the other goals stay. The token is a step of its own with
    /// the main goal before and after it (Lean's node on it), recorded as a
    /// [`StepKind::Separator`]: a token step that changes no goal.
    fn run_unfinished(&mut self, state: TacticState, seq: &TacticSeq) -> Result<TacticState, Fail> {
        let Some((main, rest)) = state.goals.split_first() else {
            // `closeUsingOrAdmit` on no goals: Lean's "No goals to be solved" at the token.
            let kind = self.goal_shape(GoalShape::NoGoals);
            let mut fail = self.fail(None, kind, "No goals to be solved".into(), state);
            fail.at = Some(seq.span.clone());
            return Err(fail);
        };
        let (main, rest) = (main.clone(), rest.to_vec());
        let focused = std::slice::from_ref(&main);
        let t0 = Stopwatch::start(self.timing());
        let text = recorder::text_of(&seq.span).unwrap_or_default();
        let id = self
            .open(
                StepKind::Separator,
                None,
                (&text, &text),
                (&seq.span, seq.bytes),
                focused,
            )
            .map(|(id, _)| id);
        let kind = match certify_confirmed(ConfirmedClass::UnfinishedSequence, true) {
            Ok(cert) => StepErrorKind::UnsolvedGoals(cert),
            Err(limit) => StepErrorKind::NotChecked(limit),
        };
        let mut fail = self.fail(
            id,
            kind,
            unsolved_message(self.env, focused),
            with_goals(&state, vec![main.clone()]),
        );
        fail.at = Some(seq.span.clone());
        self.close(id, focused, None, t0);
        if self.recovering() {
            self.report(&mut fail);
            recorder::admit_goal(main.key.clone(), AdmissionCause::Error);
            Ok(with_goals(&state, rest))
        } else {
            Err(append_rest(fail, &rest))
        }
    }

    /// Runs one written tactic as a step.
    pub fn run_node(&mut self, state: TacticState, node: &TacticNode) -> Result<TacticState, Fail> {
        let t0 = Stopwatch::start(self.timing());
        let path = if self.record {
            recorder::path_of(&node.span)
        } else {
            None
        };
        let opened = self.open(
            StepKind::Tactic,
            path.clone(),
            (node.name(), &node.text),
            (&node.span, node.bytes),
            &state.goals,
        );
        let step = opened.map(|(id, run)| StepCtx { id, run, path });
        let result = self.dispatch(state, node, step.as_ref());
        let id = step.as_ref().map(|s| s.id);
        match &result {
            Ok(s) => self.close(id, &s.goals, None, t0),
            Err(f) => {
                let error = (f.owner.is_some() && f.owner == id).then(|| StepError {
                    kind: f.kind.clone(),
                    message: f.message.clone(),
                    reported: f.reported,
                    at: f.at.clone(),
                });
                self.close(id, &f.state.goals, error, t0);
            }
        }
        result
    }

    fn dispatch(
        &mut self,
        state: TacticState,
        node: &TacticNode,
        step: Option<&StepCtx>,
    ) -> Result<TacticState, Fail> {
        let owner = step.map(|s| s.id);
        match &node.kind {
            TacticKind::Call(call) => self.run_call(state, node, call, step),
            TacticKind::Then(first, second) => self.run_then(state, first, second, owner),
            TacticKind::Focus(seq) => self.run_focus(state, node, seq, step),
            TacticKind::Case { tags, body, .. } => self.run_case(state, node, tags, body, step),
            TacticKind::Next { binders, body } => self.run_next(state, node, binders, body, step),
            TacticKind::First(alts) => self.run_first(state, alts, owner),
            TacticKind::Try(seq) => {
                let saved = (self.recover, self.err_to_sorry);
                self.recover = false;
                self.err_to_sorry = false;
                let r = self.run_seq(state.clone(), seq);
                (self.recover, self.err_to_sorry) = saved;
                match r {
                    Ok(s) => Ok(s),
                    // A named outcome is no failure Lean's `try` would catch: OxiLean does not
                    // know what Lean's tactic does there, so the sequence stops.
                    Err(f) if f.kind.is_named_outcome() => Err(f),
                    Err(_) => Ok(state),
                }
            }
            TacticKind::Repeat(seq) => {
                let saved = (self.recover, self.err_to_sorry);
                self.recover = false;
                self.err_to_sorry = false;
                let mut cur = state;
                // Lean's `repeat` (`Lean.Elab.Tactic.evalRepeat`) is `while true do try
                // evalTactic tac catch _ => break`: it runs until the tactic fails, with no
                // bound. A tactic that never fails (`repeat skip`) never ends there (measured on
                // Lean 4.37: memory grows until the process is killed). OxiLean stops after
                // `REPEAT_LIMIT` rounds and says so, instead of going on as if `repeat` had ended.
                let mut ended = false;
                let mut named: Option<Fail> = None;
                for _ in 0..REPEAT_LIMIT {
                    match self.run_seq(cur.clone(), seq) {
                        Ok(next) => cur = next,
                        Err(f) => {
                            if f.kind.is_named_outcome() {
                                named = Some(f);
                            }
                            ended = true;
                            break;
                        }
                    }
                }
                (self.recover, self.err_to_sorry) = saved;
                if let Some(f) = named {
                    return Err(f);
                }
                if !ended {
                    let kind = StepErrorKind::NotChecked(Limit::new(
                        LimitKind::CouldNotCheck,
                        repeat_limit_message(),
                    ));
                    return Err(self.fail(owner, kind, repeat_limit_message(), cur));
                }
                Ok(cur)
            }
            TacticKind::AllGoals(seq) => self.run_all_goals(state, owner, |w, s| w.run_seq(s, seq)),
            TacticKind::AnyGoals(seq) => self.run_any_goals(state, seq, owner),
            TacticKind::Paren(seq) | TacticKind::Nested(seq) => self.run_seq(state, seq),
            // Lean's partial syntax holds the bare token where a tactic node belongs
            // (`TacticKind::Bare`): `evalTactic` finds no elaborator for it.
            TacticKind::Bare => {
                let kind = self.confirmed(ConfirmedClass::UnexpectedTactic, true);
                Err(self.fail(
                    owner,
                    kind,
                    format!("Unexpected tactic\n  {}", node.text),
                    state,
                ))
            }
        }
    }

    /// `t₁ <;> t₂`: `t₁` on the main goal, then `t₂` on every goal it produced (Lean's
    /// `focus (t₁; all_goals t₂)`).
    fn run_then(
        &mut self,
        state: TacticState,
        first: &TacticNode,
        second: &TacticNode,
        owner: Option<usize>,
    ) -> Result<TacticState, Fail> {
        let Some((main, rest)) = state.goals.split_first() else {
            // Lean's `focus` fails before `t₁` runs: the message covers the whole `t₁ <;> t₂`.
            // Lean's info tree gives it to `t₁` (a node that did not run); OxiLean has steps
            // only for the nodes that run, so the `<;>` owns it (a pinned difference of the step
            // oracle, `r3e_tactic_sites` `then_none`).
            let kind = self.goal_shape(GoalShape::NoGoals);
            return Err(self.fail(owner, kind, "No goals to be solved".into(), state));
        };
        let rest = rest.to_vec();
        let focused = with_goals(&state, vec![main.clone()]);
        let after_first = self
            .run_node(focused, first)
            .map_err(|f| append_rest(f, &rest))?;
        // Lean's macro annotates the `<;>` token with the state after `t₁`.
        self.separator(first.span.end, second.span.start, "<;>", &after_first.goals);
        // A bare token as the right operand (`TacticKind::Bare`) is no tactic node of Lean's: no
        // step of its own, and its error belongs to the `<;>` (once per goal).
        let after = self
            .run_all_goals(after_first, owner, |w, s| match second.kind {
                TacticKind::Bare => {
                    let kind = w.confirmed(ConfirmedClass::UnexpectedTactic, true);
                    let mut fail = w.fail(
                        owner,
                        kind,
                        format!("Unexpected tactic\n  {}", second.text),
                        s,
                    );
                    fail.at = Some(second.span.clone());
                    Err(fail)
                }
                _ => w.run_node(s, second),
            })
            .map_err(|f| append_rest(f, &rest))?;
        let mut goals = after.goals.clone();
        goals.extend(rest);
        Ok(with_goals(&after, goals))
    }

    /// `all_goals t`: `t` on each goal; in recovering mode a failure is reported and its goal
    /// admitted (Lean's `evalAllGoals`: `logException`, `admitGoal`), the other goals still run,
    /// and then the whole tactic aborts (silently: the error is reported already).
    ///
    /// Lean's `throwAbortTactic` leaves the goals as the last run set them, and `Tactic.run`
    /// catches the abort with `getUnsolvedGoals`: the goals left are those of the LAST run
    /// (none when the last run failed: its goal was restored and admitted), not the goals of
    /// every run that succeeded. The goals of an earlier successful run stay unassigned and are
    /// never reported as unsolved (Lean's kernel then says "declaration has metavariables").
    fn run_all_goals(
        &mut self,
        state: TacticState,
        owner: Option<usize>,
        mut run: impl FnMut(&mut Self, TacticState) -> Result<TacticState, Fail>,
    ) -> Result<TacticState, Fail> {
        let _ = owner;
        let mut goals = Vec::new();
        let mut last_run_goals = Vec::new();
        let mut last_failed = false;
        let mut aborted: Option<Fail> = None;
        let mut base = state.clone();
        for goal in &state.goals {
            match run(self, with_goals(&base, vec![goal.clone()])) {
                Ok(s) => {
                    goals.extend(s.goals.iter().cloned());
                    last_run_goals = s.goals.clone();
                    last_failed = false;
                    base = with_goals(&s, Vec::new());
                }
                Err(mut f) => {
                    last_run_goals = Vec::new();
                    last_failed = true;
                    if self.recovering() {
                        // Lean's `evalAllGoals`: the error is logged and the goal admitted.
                        self.report(&mut f);
                        recorder::admit_goal(goal.key.clone(), AdmissionCause::Error);
                        aborted.get_or_insert(f);
                    } else {
                        let mut f = f;
                        let mut at = f.state.goals.clone();
                        at.extend(goals);
                        f.state = with_goals(&f.state, at);
                        return Err(f);
                    }
                }
            }
        }
        match aborted {
            Some(mut f) => {
                // `throwAbortTactic`: the block reports the goals the last run left as unsolved.
                // Measured against Lean's records (`r3j_aborted_runs`): the kernel rejects the
                // declaration when earlier runs left goals and the LAST run failed; when the
                // last run succeeded (with goals left or not), Lean adds the declaration.
                f.orphaned = last_failed && !goals.is_empty();
                f.state = with_goals(&state, last_run_goals);
                f.abort = true;
                Err(f)
            }
            None => Ok(with_goals(&base, goals)),
        }
    }

    /// `any_goals t`: `t` on each goal, failures caught; it fails only when `t` failed on every
    /// goal.
    fn run_any_goals(
        &mut self,
        state: TacticState,
        seq: &TacticSeq,
        owner: Option<usize>,
    ) -> Result<TacticState, Fail> {
        let saved = self.recover;
        self.recover = false;
        let mut goals = Vec::new();
        let mut any = false;
        let mut named: Option<Fail> = None;
        let mut base = state.clone();
        for goal in &state.goals {
            match self.run_seq(with_goals(&base, vec![goal.clone()]), seq) {
                Ok(s) => {
                    any = true;
                    goals.extend(s.goals.iter().cloned());
                    base = with_goals(&s, Vec::new());
                }
                Err(f) => {
                    if f.kind.is_named_outcome() && named.is_none() {
                        named = Some(f);
                    }
                    goals.push(goal.clone());
                }
            }
        }
        self.recover = saved;
        if let Some(f) = named {
            // A named outcome is no failure `any_goals` would catch (see `try`).
            return Err(f);
        }
        if any {
            Ok(with_goals(&base, goals))
        } else {
            let kind = StepErrorKind::NotChecked(Limit::new(
                LimitKind::CouldNotCheck,
                "`any_goals` failed on every goal",
            ));
            // Lean's `evalAnyGoals` throws with the goals the last run set (`setGoals [mvarId]`,
            // restored by the caught failure): the last goal alone.
            let last: Vec<_> = state.goals.last().cloned().into_iter().collect();
            let at = with_goals(&state, last);
            Err(self.fail(owner, kind, "failed on all goals".into(), at))
        }
    }

    /// `first | t₁ | t₂ …`: the first alternative that succeeds; all but the last run without
    /// recovery.
    fn run_first(
        &mut self,
        state: TacticState,
        alts: &[TacticSeq],
        owner: Option<usize>,
    ) -> Result<TacticState, Fail> {
        let mut last_fail = None;
        for (i, alt) in alts.iter().enumerate() {
            let last = i + 1 == alts.len();
            let saved = (self.recover, self.err_to_sorry);
            if !last {
                self.recover = false;
                self.err_to_sorry = false;
            }
            let r = self.run_seq(state.clone(), alt);
            (self.recover, self.err_to_sorry) = saved;
            match r {
                Ok(s) => return Ok(s),
                // A named outcome is no failure `first` would catch (see `try`).
                Err(f) if f.kind.is_named_outcome() => return Err(f),
                // A failure with a place and no step of its own (a sequence that runs no
                // tactic, Lean's `closeUsingOrAdmit` on no goals) is reported by `first`.
                Err(mut f) => {
                    if f.owner.is_none() && f.at.is_some() {
                        f.owner = owner;
                    }
                    last_fail = Some(f);
                }
            }
        }
        Err(last_fail.unwrap_or_else(|| {
            let kind = StepErrorKind::NotChecked(Limit::new(
                LimitKind::CouldNotCheck,
                "`first` has no alternative",
            ));
            self.fail(owner, kind, "first: no alternative".into(), state)
        }))
    }

    /// `· tacs`: the main goal alone; it must be closed (else "unsolved goals" at the bullet).
    fn run_focus(
        &mut self,
        state: TacticState,
        node: &TacticNode,
        seq: &TacticSeq,
        step: Option<&StepCtx>,
    ) -> Result<TacticState, Fail> {
        let owner = step.map(|s| s.id);
        let Some((main, rest)) = state.goals.split_first() else {
            let kind = self.goal_shape(GoalShape::NoGoals);
            return Err(self.fail(owner, kind, "No goals to be solved".into(), state));
        };
        let (main, rest) = (main.clone(), rest.to_vec());
        if let Some(step) = step {
            let t0 = Stopwatch::start(self.timing());
            let (span, bytes) = first_char(node);
            let dot = self.open(
                StepKind::FocusDot,
                step.path.clone(),
                ("·", &node.text.chars().take(1).collect::<String>()),
                (&span, bytes),
                &state.goals,
            );
            self.close(dot.map(|d| d.0), std::slice::from_ref(&main), None, t0);
        }
        let inner = with_goals(&state, vec![main]);
        self.close_or_admit(&state, inner, seq, rest, owner)
    }

    /// Runs `seq` on the single goal of `inner`; the goal must end closed. On failure (or goals
    /// left) the error is reported and the goal admitted when recovering, else the failure
    /// travels up. The result has the goals `rest`.
    pub fn close_or_admit(
        &mut self,
        base: &TacticState,
        inner: TacticState,
        seq: &TacticSeq,
        rest: Vec<Goal>,
        owner: Option<usize>,
    ) -> Result<TacticState, Fail> {
        self.close_or_admit_in(base, inner, seq, rest, owner, None)
    }

    /// [`Walker::close_or_admit`] inside the header step `header` (a `case … =>` or
    /// `| alt =>` header holding the tactics): the header closes after the tactics ran, with the
    /// goals they left, before the goal is admitted (Lean's `closeUsingOrAdmit` runs outside the
    /// header's info node).
    pub fn close_or_admit_in(
        &mut self,
        base: &TacticState,
        inner: TacticState,
        seq: &TacticSeq,
        rest: Vec<Goal>,
        owner: Option<usize>,
        header: Option<OpenStep>,
    ) -> Result<TacticState, Fail> {
        let main = inner.goals.first().and_then(|g| g.key.clone());
        let result = self.run_seq(inner, seq);
        if let Some(open) = header {
            let goals = match &result {
                Ok(s) => s.goals.clone(),
                Err(f) => f.state.goals.clone(),
            };
            self.close_open(open, &goals);
        }
        let fail = match result {
            Ok(s) if s.is_complete() => return Ok(with_goals(&s, rest)),
            Ok(s) => self.unsolved(owner, s),
            Err(f) => f,
        };
        let mut fail = append_rest(fail, &rest);
        if self.recovering() {
            self.report(&mut fail);
            recorder::admit_goal(main, AdmissionCause::Error);
            Ok(with_goals(base, rest))
        } else {
            Err(fail)
        }
    }

    /// `case tag x y => tacs` (several `| tag …` groups run one after the other).
    fn run_case(
        &mut self,
        state: TacticState,
        node: &TacticNode,
        tags: &[Located<String>],
        body: &TacticSeq,
        step: Option<&StepCtx>,
    ) -> Result<TacticState, Fail> {
        let owner = step.map(|s| s.id);
        let mut cur = state;
        for group in tags.split(|t| t.value == "|") {
            let Some((tag, binders)) = group.split_first() else {
                continue;
            };
            let Some(index) = find_tag(&cur.goals, &tag.value) else {
                let available: Vec<String> = cur
                    .goals
                    .iter()
                    .filter_map(super::render::user_name)
                    .collect();
                let message = case_tag_not_found(&tag.value, &available);
                let faithful = !self.unfaithful.get();
                let kind = self.confirmed(ConfirmedClass::CaseTagNotFound, faithful);
                return Err(self.fail(owner, kind, message, cur));
            };
            let mut goals = cur.goals.clone();
            let selected = goals.remove(index);
            let names: Vec<&str> = binders.iter().map(|b| b.value.as_str()).collect();
            cur = self.run_selected(&cur, selected, goals, &names, node, body, step)?;
        }
        Ok(cur)
    }

    /// `next x y => tacs`: `case` on the main goal.
    fn run_next(
        &mut self,
        state: TacticState,
        node: &TacticNode,
        binders: &[Located<String>],
        body: &TacticSeq,
        step: Option<&StepCtx>,
    ) -> Result<TacticState, Fail> {
        let owner = step.map(|s| s.id);
        let Some((main, rest)) = state.goals.split_first() else {
            let kind = self.goal_shape(GoalShape::NoGoals);
            return Err(self.fail(owner, kind, "No goals to be solved".into(), state));
        };
        let names: Vec<&str> = binders.iter().map(|b| b.value.as_str()).collect();
        self.run_selected(
            &state,
            main.clone(),
            rest.to_vec(),
            &names,
            node,
            body,
            step,
        )
    }

    /// The body of a `case` / `next`: the selected goal untagged, its last inaccessible
    /// hypotheses renamed, run to the end; the result has the other goals.
    #[allow(clippy::too_many_arguments)]
    fn run_selected(
        &mut self,
        base: &TacticState,
        selected: Goal,
        others: Vec<Goal>,
        names: &[&str],
        node: &TacticNode,
        body: &TacticSeq,
        step: Option<&StepCtx>,
    ) -> Result<TacticState, Fail> {
        let before = vec![selected.clone()];
        let mut goal = rename_inaccessible(&selected, names);
        goal.tag = None;
        let mut after = vec![goal];
        if let Some(StepCtx {
            path: Some(path),
            run,
            ..
        }) = step
        {
            assign_keys(
                &before,
                &mut after,
                &KeySource {
                    decl: self.decl.clone(),
                    step: path.clone(),
                    run: *run,
                    origin: GoalOrigin::Step,
                },
            );
        }
        // The header `case tag =>` alone (Lean's node on the `case` token and the arrow); the
        // body runs inside it.
        let header_span = if faults::active(TraceFault::CaseHeaderCoversBody) {
            node.span.clone()
        } else {
            header_span(node)
        };
        let header = self.open_within(
            step,
            StepKind::CaseHeader,
            (node.name(), header_text(node)),
            &header_span,
            &after,
            None,
        );
        let inner = with_goals(base, after);
        self.close_or_admit_in(base, inner, body, others, step.map(|s| s.id), Some(header))
    }

    /// Runs a tactic call (the leaf dispatcher) and gives the goals it created their keys.
    fn run_call(
        &mut self,
        state: TacticState,
        node: &TacticNode,
        call: &oxilean_parse::TacticCall,
        step: Option<&StepCtx>,
    ) -> Result<TacticState, Fail> {
        let owner = step.map(|s| s.id);
        self.keyed_by_parts = false;
        super::term::take_term_error();
        super::term::take_term_unsupported();
        let result = crate::elaborate::tactic_terms::with_err_to_sorry(self.err_to_sorry, || {
            self.leaf(&state, node, call, step)
        });
        let term_error = super::term::take_term_error();
        let term_unsupported = super::term::take_term_unsupported();
        let keyed = std::mem::take(&mut self.keyed_by_parts);
        if let Ok(after) = &result {
            self.note_ran(&call.name, &state, after);
        }
        match result {
            Ok(after) if keyed => Ok(after),
            Ok(mut after) => {
                if let Some(StepCtx {
                    path: Some(path),
                    run,
                    ..
                }) = step
                {
                    assign_keys(
                        &state.goals,
                        &mut after.goals,
                        &KeySource {
                            decl: self.decl.clone(),
                            step: path.clone(),
                            run: *run,
                            origin: GoalOrigin::Step,
                        },
                    );
                }
                Ok(after)
            }
            Err(LeafError::Tactic(TacticError::UnknownTactic(name))) => {
                let name = if name.is_empty() {
                    call.name.clone()
                } else {
                    name
                };
                Err(self.fail(
                    owner,
                    StepErrorKind::Unsupported(name.clone()),
                    format!("unsupported tactic: {name}"),
                    state,
                ))
            }
            // A term of the tactic needs what OxiLean's elaborator does not have yet: the step is
            // the named outcome "unsupported" (its goals stay, the rest of its sequence does not
            // run), never a failure of the user's proof (GK-B04).
            Err(LeafError::Tactic(_)) if term_unsupported.is_some() => {
                let message = term_unsupported.unwrap_or_default();
                let kind = match crate::verdict::forged_certificate() {
                    Some(cert) => StepErrorKind::Failed(cert),
                    None => StepErrorKind::Unsupported(call.name.clone()),
                };
                Err(self.fail(owner, kind, message, state))
            }
            // The tactic's check failed with a certificate: Lean's tactic fails here too.
            Err(LeafError::User(user)) => {
                Err(self.fail(owner, StepErrorKind::Failed(user.cert), user.message, state))
            }
            // Lean's `getMainGoal` on no goals: "No goals to be solved"
            // (`Lean/Elab/Tactic/Basic.lean:340`), certain when the goals are Lean's.
            Err(LeafError::Tactic(TacticError::NoGoals)) if state.goals.is_empty() => {
                let kind = self.goal_shape(GoalShape::NoGoals);
                Err(self.fail(owner, kind, "No goals to be solved".into(), state))
            }
            Err(LeafError::Tactic(err)) => {
                let message = tactic_error_message(&err);
                // A term of the tactic that failed to elaborate with an error charged to the user:
                // Lean reports the error there.
                let term_error = term_error
                    .filter(|t| !t.message.is_empty() && message.contains(t.message.as_str()));
                let Some(term_error) = term_error else {
                    // The boundary of the legacy tactics (decision D1): a failure without a
                    // certificate is the named outcome "OxiLean could not check this step".
                    let limit = Limit::new(LimitKind::CouldNotCheck, message.clone());
                    return Err(self.fail(owner, StepErrorKind::NotChecked(limit), message, state));
                };
                let at = term_error
                    .at
                    .clone()
                    .filter(|_| !faults::active(TraceFault::TermErrorAtStepRange));
                let abort = at.is_some() && matches!(call.name.as_str(), "rw" | "rewrite" | "rwa");
                // A `by` Lean cannot elaborate (cut by a comment that never ends) throws past
                // `exceptionToSorry`: the tactic fails.
                let sorried = at.is_some()
                    && !message.starts_with(BY_NOT_ELABORATED)
                    && self.err_to_sorry
                    && matches!(call.name.as_str(), "exact" | "apply" | "refine")
                    && !faults::active(TraceFault::TermErrorNotSorried);
                let kind = StepErrorKind::Failed(term_error.cert);
                let mut fail = self.fail(owner, kind, message, state.clone());
                fail.at = at;
                fail.abort = abort;
                if sorried {
                    // The term stands as `sorry`: the error is reported at it, the main goal is
                    // closed, and the tactic succeeds.
                    self.report(&mut fail);
                    let mut after = state;
                    if !after.goals.is_empty() {
                        after.goals.remove(0);
                    }
                    return Ok(after);
                }
                Err(fail)
            }
            Err(LeafError::Fail(f)) => Err(f),
        }
    }
}

/// How many rounds `repeat` runs at most.
pub const REPEAT_LIMIT: usize = 512;

/// The error of a `repeat` stopped by [`REPEAT_LIMIT`]. The bound is OxiLean's: Lean's
/// `repeat` (`Lean.Elab.Tactic.evalRepeat`, a `while true` loop) runs until its tactic fails, so
/// with a tactic that never fails it runs until the heartbeat limit stops the command (recorded
/// with real Lean 4.37 under `set_option maxHeartbeats 1000 in`: "(deterministic) timeout at
/// `«tactic execution»`, maximum number of heartbeats (1000) has been reached", at the
/// `repeat`; with the default limit the process grew past 4 GB first). The sentence starts with
/// "OxiLean" so that the step is not presented as "Lean may accept it" (Lean does not).
pub fn repeat_limit_message() -> String {
    format!(
        "OxiLean stopped `repeat` after {REPEAT_LIMIT} rounds in which its tactic never failed \
         (this bound is OxiLean's): Lean's `repeat` has no bound and runs until the heartbeat \
         limit stops it with \"(deterministic) timeout at `«tactic execution»`, maximum number \
         of heartbeats (…) has been reached\", so Lean does not finish this proof either"
    )
}

/// The error of a leaf tactic: a tactic error (the step fails on its goals before) or a failure
/// that already travelled up from a nested step.
#[derive(Debug)]
pub enum LeafError {
    /// The tactic failed and no certificate says that Lean's fails too: at the boundary of
    /// `Walker::run_call` the step becomes the named outcome "OxiLean could not check this
    /// step" (or `unsupported tactic` for [`TacticError::UnknownTactic`]).
    Tactic(TacticError),
    /// The tactic failed, and Lean's tactic fails here too (the certificate says why).
    User(crate::verdict::UserError),
    /// A nested step failed and the failure goes on up.
    Fail(Fail),
}

impl From<TacticError> for LeafError {
    fn from(e: TacticError) -> Self {
        LeafError::Tactic(e)
    }
}

/// The message of a tactic error as the diagnostic shows it.
pub fn tactic_error_message(err: &TacticError) -> String {
    match err {
        TacticError::GoalNotFound(n) => format!("goal not found: {n}"),
        TacticError::NoGoals => "No goals to be solved".to_string(),
        TacticError::TooManyGoals => "too many goals".to_string(),
        TacticError::TypeMismatch(m) => m.clone(),
        TacticError::TypeMismatchDetailed {
            expected,
            actual,
            context,
        } => format!("type mismatch ({context}): expected {expected}, got {actual}"),
        TacticError::UnknownTactic(n) => format!("unsupported tactic: {n}"),
        TacticError::InvalidArg(m) => m.clone(),
        TacticError::InternalError(m) => m.clone(),
    }
}

/// Lean's "unsolved goals" message: the goals, as the infoview prints them.
pub fn unsolved_message(env: &Environment, goals: &[Goal]) -> String {
    let printed: Vec<String> = goals.iter().map(|g| render_goal(env, g).pretty).collect();
    format!("unsolved goals\n{}", printed.join("\n\n"))
}

fn append_rest(mut fail: Fail, rest: &[Goal]) -> Fail {
    let mut goals = fail.state.goals.clone();
    goals.extend(rest.iter().cloned());
    fail.state = with_goals(&fail.state, goals);
    fail
}

/// The span of the first character of `node` (the `·` of a bullet).
fn first_char(node: &TacticNode) -> (Span, Option<ByteRange>) {
    let mut span = node.span.clone();
    span.end = span.start + 1;
    let width = node.text.chars().next().map_or(1, char::len_utf8);
    let bytes = node.bytes.map(|b| ByteRange {
        start: b.start,
        end: b.start + width,
    });
    (span, bytes)
}

/// The id of the block step `id` as an entry path for its `by` token: the token belongs to the
/// block's run (see [`recorder::open_step`]).
fn entry_path(id: Option<usize>) -> Option<StepPath> {
    id.and_then(recorder::path_of_step)
}

/// The character span of a `case … =>` / `next … =>` header: from the keyword to the end of
/// `=>` (the whole tactic when it has no arrow).
fn header_span(node: &TacticNode) -> Span {
    let text = header_text(node);
    let mut span = node.span.clone();
    span.end = (span.start + text.chars().count()).min(span.end);
    span
}

/// The text of a `case … =>` / `next … =>` header.
fn header_text(node: &TacticNode) -> &str {
    match node.text.find("=>") {
        Some(i) => &node.text[..i + 2],
        None => &node.text,
    }
}

/// The goal a `case` tag selects: the goal with that tag, else one whose tag ends with it, else
/// one whose tag starts with it (Lean's `findTag?`); `_` selects the main goal.
pub fn find_tag(goals: &[Goal], tag: &str) -> Option<usize> {
    if tag == "_" {
        return (!goals.is_empty()).then_some(0);
    }
    let tags: Vec<Option<String>> = goals.iter().map(super::render::user_name).collect();
    let comps = |s: &str| s.split('.').map(str::to_string).collect::<Vec<_>>();
    let want = comps(tag);
    if let Some(i) = tags.iter().position(|t| t.as_deref() == Some(tag)) {
        return Some(i);
    }
    if let Some(i) = tags
        .iter()
        .position(|t| t.as_deref().is_some_and(|t| comps(t).ends_with(&want)))
    {
        return Some(i);
    }
    tags.iter()
        .position(|t| t.as_deref().is_some_and(|t| comps(t).starts_with(&want)))
}

/// `goal` with its last inaccessible hypotheses renamed to `names` (in order; `_` keeps one
/// inaccessible), as `rename_i` does.
pub fn rename_inaccessible(goal: &Goal, names: &[&str]) -> Goal {
    let mut out = goal.clone();
    if names.is_empty() {
        return out;
    }
    let display: Vec<String> = {
        let names: Vec<String> = goal.hypotheses.iter().map(|(n, _)| n.to_string()).collect();
        super::render::display_names(&names)
    };
    let hidden: Vec<usize> = display
        .iter()
        .enumerate()
        .filter(|(_, d)| d.contains(super::render::INACCESSIBLE))
        .map(|(i, _)| i)
        .collect();
    let take = names.len().min(hidden.len());
    let targets = &hidden[hidden.len() - take..];
    for (slot, new_name) in targets.iter().zip(&names[names.len() - take..]) {
        if *new_name == "_" {
            continue;
        }
        let fvar = super::render::hyp_fvar(goal, *slot);
        let new = oxilean_kernel::Name::str(*new_name);
        let old = out.hypotheses[*slot].0.clone();
        out.hypotheses[*slot].0 = new.clone();
        if let Some(entry) = out.local_ctx.iter_mut().rev().find(|e| e.0 == old) {
            entry.0 = new.clone();
        }
        if let Some(fvar) = fvar {
            out.fvars.push((new, fvar));
        }
    }
    out
}

/// Whether `target` is an equation, an `Iff` or a `HEq` (a goal Lean's `rw` tries to close with
/// `rfl`).
fn is_equation_like(target: &oxilean_kernel::Expr) -> bool {
    let mut head = target;
    while let oxilean_kernel::Expr::App(f, _) = head {
        head = f;
    }
    matches!(head, oxilean_kernel::Expr::Const(n, _)
        if matches!(n.to_string().as_str(), "Eq" | "Iff" | "HEq"))
}

/// Whether `e` (in weak head normal form) has a rigid head: a sort, a binder, a local that is
/// no metavariable, or an inductive type; never a definition that did not unfold, an axiom or
/// opaque constant of the prelude, or a metavariable.
pub(super) fn rigid_head(env: &Environment, e: &oxilean_kernel::Expr) -> bool {
    use oxilean_kernel::Expr;
    let mut head = e;
    while let Expr::App(f, _) = head {
        head = f;
    }
    match head {
        Expr::Sort(_) | Expr::Pi(..) => true,
        Expr::FVar(id) => id.0 < crate::unify::MVAR_OFFSET,
        Expr::Const(name, _) => env.get_inductive_val(name).is_some(),
        _ => false,
    }
}

/// Lean's message for a `case` whose tag names no goal (`getCaseGoals.notFound`,
/// `Lean/Elab/Tactic/BuiltinTactic.lean:558`). Lean's hint shows each suggestion as an edit of
/// the written tag (struck-through and underlined letters, [`super::hint_diff`]).
pub(super) fn case_tag_not_found(tag: &str, available: &[String]) -> String {
    let named: Vec<&String> = available.iter().filter(|n| !n.is_empty()).collect();
    let hint = match named.as_slice() {
        [] => "Note: There are no cases to select.".to_string(),
        // Lean's `MessageData.hint` with a suggestion per tag: the inline diff from the tag
        // written to the suggested one ([`super::hint_diff`]).
        [one] => format!(
            "Hint: The only available case tag is `{one}`.\n  {}",
            super::hint_diff::suggestion_diff(tag, one)
        ),
        many => {
            let lines: Vec<String> = many
                .iter()
                .map(|n| format!("  • `{n}`: {}", super::hint_diff::suggestion_diff(tag, n)))
                .collect();
            format!("Hint: Available tags:\n{}", lines.join("\n"))
        }
    };
    format!("Case tag `{tag}` not found.\n\n{hint}")
}
