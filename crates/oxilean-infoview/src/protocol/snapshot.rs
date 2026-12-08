//! The snapshot: what the infoview shows for one cursor position.

use super::flow::{DataFlowSlot, EffectFlowSlot};
use super::types::{
    DeclStatus, Diagnostic, Goal, Position, Range, Signature, StepError, StepErrorKind,
};
use serde::{Deserialize, Serialize};

/// The state of the file and of the declaration under the cursor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Snapshot {
    /// The file (`file://…`), when the snapshot was made for a named file.
    pub uri: Option<String>,
    /// The elaboration of the file the snapshot was made from (counted by the session from 1;
    /// 0 for a snapshot made outside a session).
    pub generation: u64,
    /// The cursor.
    pub position: Position,
    /// Where the cursor is.
    pub at: CursorPlace,
    /// The declaration under the cursor (see [`CursorPlace`]), with its proof.
    pub block: Option<Block>,
    /// The diagnostics whose range holds the cursor (including parse errors that belong to no
    /// declaration).
    pub diagnostics_here: Vec<Diagnostic>,
    /// The command under the cursor, when the parser did not parse it (in full: the cursor lies
    /// in no parsed declaration): its text's range and the parser's first error in it. Set with
    /// [`CursorPlace::UnparsedCommand`], and with [`CursorPlace::AfterDeclaration`] when the
    /// cursor is in the rest of a command whose start the parser read as that declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unparsed: Option<UnparsedCommand>,
    /// The outline of the file: every parsed declaration, in source order.
    pub outline: Vec<OutlineEntry>,
    /// File-level counts.
    pub file: FileSummary,
}

/// A command the parser did not parse (in full).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UnparsedCommand {
    /// The command's text: from the command keyword (or the end of the last parsed
    /// declaration) to the next command keyword.
    pub range: Range,
    /// The parser's first error in it.
    pub message: String,
}

/// Where the cursor is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "place", rename_all = "snake_case")]
#[non_exhaustive]
pub enum CursorPlace {
    /// Inside the range of declaration `decl` (an index into the outline; the innermost one that
    /// is not a `namespace` / `section` / `mutual` container).
    Declaration {
        /// The outline index.
        decl: usize,
    },
    /// After the end of declaration `decl` and before the next one: the whitespace, comments or
    /// unparsed text after it. (The parser can end a declaration early, so declaration ranges
    /// do not tile the file.) The block is that declaration: the trailing whitespace of its
    /// last tactic still shows that tactic's state, as in Lean.
    AfterDeclaration {
        /// The outline index.
        decl: usize,
    },
    /// Before the first declaration (or in a file without declarations).
    BeforeFirstDeclaration,
    /// In the text of a command the parser did not parse, which no parsed declaration belongs
    /// to (`unparsed` says which command and gives the parser's error). There is no block: the
    /// declaration before it (`after`, when there is one) is not under the cursor. (The rest of
    /// a command whose start the parser read as a declaration is `after_declaration` of that
    /// declaration, with `unparsed` set.)
    UnparsedCommand {
        /// The outline index of the last parsed declaration before the command, if any.
        after: Option<usize>,
    },
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// File-level counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FileSummary {
    /// Parsed declarations.
    pub decls: usize,
    /// Error diagnostics.
    pub errors: usize,
    /// Warning diagnostics.
    pub warnings: usize,
    /// Whether the elaboration stopped at the first error.
    pub stopped_early: bool,
    /// Wall-clock time of the elaboration in microseconds, when measured.
    pub elapsed_us: Option<u64>,
}

/// One declaration of the outline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OutlineEntry {
    /// Index in the outline (source order).
    pub index: usize,
    /// The name as written (`null` for an `example` or an anonymous `instance`).
    pub name: Option<String>,
    /// The keyword it is written with (`theorem`, `def`, `example`, `namespace`, …).
    pub keyword: String,
    /// What became of it.
    pub status: DeclStatus,
    /// Its range. (The parser can end a declaration early: the range may be shorter than its
    /// text, and the rest is a separate parse error.)
    pub range: Range,
    /// Where its own warnings go: the name as written, or the keyword of an `example`.
    pub selection: Option<Range>,
    /// Number of `by` blocks.
    pub tactic_blocks: usize,
    /// Number of traced tactic steps (0 without a trace).
    pub steps: usize,
    /// Error diagnostics of the declaration.
    pub errors: usize,
    /// Warning diagnostics of the declaration.
    pub warnings: usize,
}

/// The declaration under the cursor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Block {
    /// Index in the outline.
    pub decl: usize,
    /// The name as written.
    pub name: Option<String>,
    /// The keyword it is written with (`theorem`, `def`, `example`, …).
    pub keyword: String,
    /// What became of it.
    pub status: DeclStatus,
    /// Its range.
    pub range: Range,
    /// Its selection range.
    pub selection: Option<Range>,
    /// Its input (parameters) and output (type), as written.
    pub signature: Signature,
    /// Its proof: the proof DAG and the current node, or why there is none.
    pub proof: ProofState,
    /// The data-flow DAG of the term under the cursor (term proofs, definitions, term
    /// arguments of tactics), or why there is none.
    pub data_flow: DataFlowSlot,
    /// The effect-flow slot (`do` code): why it carries no graph in this release.
    pub effect_flow: EffectFlowSlot,
    /// Every diagnostic of the declaration.
    pub diagnostics: Vec<Diagnostic>,
    /// Elaboration time of the declaration in microseconds, when measured.
    pub elapsed_us: Option<u64>,
}

/// The tactic proof of a declaration, or why it has none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProofState {
    /// The tactic steps were traced.
    Traced {
        /// The proof DAG.
        dag: ProofDag,
        /// What the cursor selects in it.
        current: Current,
    },
    /// No tactic steps: the reason.
    Untraced {
        /// Why there is no trace.
        reason: UntracedReason,
    },
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// Why a declaration has no traced tactic steps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
#[non_exhaustive]
pub enum UntracedReason {
    /// The declaration has no `by` block: a term-mode proof, a definition, or a command without
    /// a proof. (Lean's infoview shows no tactic goals there either.)
    NoTacticBlocks,
    /// The declaration has `by` blocks, but the elaborator stopped before it reached them; the
    /// first error of the declaration says why.
    NotReachedByElaborator {
        /// The declaration's first error, when there is one.
        cause: Option<Box<Diagnostic>>,
    },
    /// The declaration was not processed: an earlier error stopped the run.
    NotProcessed,
    /// Tactic tracing was switched off for this elaboration.
    TracingOff,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// What the cursor selects in a proof DAG, by Lean's infoview rule (see the crate
/// documentation, "The current node").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Current {
    /// The selected node: the first entry of `shown`, or `null` when the cursor selects no step
    /// (Lean's infoview then shows no tactic goals).
    pub node: Option<usize>,
    /// Every selected node with the side whose goals are shown. Usually one; several when a
    /// tactic ran several times at the same place (`all_goals`, `<;>`).
    pub shown: Vec<ShownNode>,
    /// The goals shown: the selected sides' goals, concatenated in the order of `shown`.
    pub goals: Vec<Goal>,
}

/// One selected node and the side of it whose goals are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ShownNode {
    /// The node id.
    pub node: usize,
    /// Which goals are shown.
    pub side: Side,
}

/// Goals before or after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Side {
    /// The goals before the step.
    Before,
    /// The goals after the step.
    After,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// The proof DAG of one declaration, built from its traced tactic steps.
///
/// Nodes are the steps, with dense ids equal to their index. `parent` / `children` follow the
/// goal lineage: a node's parent is the node that created the goal it works on (its focused
/// goal); `edges` hold every lineage edge (one per goal a node works on). `step_parent` /
/// `step_children` give the syntactic nesting of the steps (a tactic inside a `·`, a `first`, a
/// nested `by`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ProofDag {
    /// The declaration name used in the goal keys.
    pub decl: String,
    /// The nodes, `nodes[i].id == i`, in the order the steps started.
    pub nodes: Vec<Node>,
    /// The roots: the top-level `by` blocks.
    pub roots: Vec<usize>,
    /// Every lineage edge.
    pub edges: Vec<Edge>,
    /// Nodes that are neither roots nor have a lineage parent, with the reason.
    pub orphans: Vec<Orphan>,
}

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum NodeKind {
    /// A whole `by` block.
    Block,
    /// The `by` keyword of a block: it holds the block's tactics.
    ByToken,
    /// A run of a written tactic.
    Tactic,
    /// The `·` token of a bullet.
    FocusDot,
    /// The `case tag =>` / `next =>` header: it holds the body's tactics.
    CaseHeader,
    /// The header `| ctor x y =>` of an alternative of `cases` / `induction`: it holds the
    /// alternative's tactics.
    AltHeader,
    /// A part of a written tactic shown on its own: one name of `intro a b c`, one rule of
    /// `rw [r₁, r₂]`, the closing `]` of `rw`, the head `cases h with`.
    Part,
    /// A separator token (`;`, the `<;>` of `t₁ <;> t₂`): the goals after the tactic before it.
    Separator,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// One step of the proof.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Node {
    /// Dense id, equal to the index in [`ProofDag::nodes`].
    pub id: usize,
    /// What the node is.
    pub kind: NodeKind,
    /// The tactic name (`exact`, `·`, `case`, `first`, …; `by` for a block).
    pub name: String,
    /// The source text of the step.
    pub text: String,
    /// The written path of the tactic (see the crate documentation).
    pub path: Option<Vec<usize>>,
    /// Which run of the written tactic this is (0 for the first).
    pub run: usize,
    /// The source range.
    pub range: Range,
    /// The lineage parent: the node that created the focused goal.
    pub parent: Option<usize>,
    /// The lineage children: the nodes whose focused goal this node created.
    pub children: Vec<usize>,
    /// Depth in the lineage forest (roots and orphans are 0).
    pub depth: usize,
    /// The syntactically enclosing step.
    pub step_parent: Option<usize>,
    /// The syntactically nested steps.
    pub step_children: Vec<usize>,
    /// The key of the focused goal before the step.
    pub focus: Option<String>,
    /// The keys of the goals the step works on: the focused goal and every goal it closed or
    /// replaced.
    pub works_on: Vec<String>,
    /// The keys of the goals the step created.
    pub produced: Vec<String>,
    /// Every goal before the step.
    pub goals_before: Vec<Goal>,
    /// Every goal after the step; empty when [`Node::after_not_run`] holds.
    pub goals_after: Vec<Goal>,
    /// Whether the goals after the step are unknown: OxiLean did not run the step (a named
    /// outcome) or it failed, or such a step stopped it (`DeclTrace::after_not_run` of the
    /// elaborator). No goals are shown after it ("step not run: no goal is shown"), and
    /// `goals_after` and `diff` are empty. Absent in a message of an older server: `false`.
    #[serde(default)]
    pub after_not_run: bool,
    /// The changes from `goals_before` to `goals_after` (empty when the goals after are not
    /// known).
    pub diff: GoalDiff,
    /// Whether this step and its subproof are done: no error in the step or the steps nested in
    /// it, and every goal it created is closed, recursively, by complete steps.
    pub is_complete: bool,
    /// The step's error.
    pub error: Option<StepError>,
    /// The unsupported tactic's name, when the step is the named outcome
    /// `unsupported tactic: <name>`.
    pub unsupported: Option<String>,
    /// The diagnostics of this step.
    pub diagnostics: Vec<Diagnostic>,
    /// The time the step took in microseconds, when measured.
    pub elapsed_us: Option<u64>,
}

impl Node {
    /// The text shown where the goals after this step are not known ([`Node::after_not_run`]),
    /// by why: the step did not run (a named outcome), it failed, or a step inside it stopped.
    /// One wording for every surface (the terminal infoview, the language server's hover).
    pub fn not_run_text(&self) -> &'static str {
        let unsupported = self.unsupported.is_some()
            || self
                .error
                .as_ref()
                .is_some_and(|e| matches!(e.kind, StepErrorKind::Unsupported { .. }));
        if unsupported {
            "step not run: no goal is shown"
        } else if self.error.as_ref().is_some_and(|e| e.reported) {
            "step failed: no goal is shown"
        } else {
            "stopped inside: no goal is shown"
        }
    }
}

/// A lineage edge: `to` works on `goal`, which `from` created ([`EdgeKind::Created`]) or which
/// `from` focuses on for the steps nested in it ([`EdgeKind::Focus`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Edge {
    /// The node that created the goal, or the focusing node that holds `to`.
    pub from: usize,
    /// The node that works on it.
    pub to: usize,
    /// The goal's key.
    pub goal: String,
    /// Why `from` is the source of the goal for `to`.
    pub kind: EdgeKind,
}

/// The kind of a lineage edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EdgeKind {
    /// `from` created the goal.
    Created,
    /// `from` is the nearest step enclosing `to` (in the step nesting) that works on the goal: a
    /// bullet, a `case` header, an alternative header, a `by` token, a combinator, or the
    /// written tactic of a part. The steps inside a bullet hang under the bullet.
    Focus,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// A node without a lineage parent that is not a root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Orphan {
    /// The node.
    pub node: usize,
    /// Why it has no parent.
    pub why: OrphanReason,
}

/// Why a node has no lineage parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum OrphanReason {
    /// The step ran on no goal (a `first` run by `repeat` after the goals were closed).
    NoGoal,
    /// No step of the declaration created the focused goal.
    CreatorUnknown,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// The changes from the goals before a step to the goals after it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GoalDiff {
    /// One entry per goal after (in order), then one per goal before that is gone (`closed`,
    /// `set_aside`, `admitted` or `sorry`).
    pub goals: Vec<GoalChange>,
}

impl GoalDiff {
    /// The diff of `goals`.
    pub fn new(goals: Vec<GoalChange>) -> Self {
        Self { goals }
    }
}

/// What happened to a goal (or a hypothesis).
///
/// A goal before a step that is not after it is never just `removed` in a node's diff: the
/// entry says why it is gone, `closed`, `set_aside`, `admitted` or `sorry`. `removed` is the
/// kind of a hypothesis that is gone (and of a goal in a diff made without a trace,
/// [`crate::dag::goal_diff`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChangeKind {
    /// New, from no goal before.
    Added,
    /// Changed from a goal before (its `parent`).
    Changed,
    /// A hypothesis that is gone; a goal that is gone, in a diff made without a trace.
    Removed,
    /// A goal the step (or the steps nested in it) closed: no goal descending from it was
    /// admitted inside the step, and it does not come back after the step.
    Closed,
    /// A goal the step only set aside: it is still open and a later step works on it (the
    /// other goals at a `·`, at a `case` / `next` header, at a focusing combinator).
    SetAside,
    /// A goal admitted after an error: the proof of it (or of a goal descending from it) failed
    /// or left goals inside the step, the error was reported, and Lean's recovery admitted the
    /// goal so that the sequence goes on. Not proved.
    Admitted,
    /// A goal admitted by the user's `sorry` / `admit` inside the step. Not proved.
    Sorry,
    /// The same goal (same key) before and after.
    Unchanged,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// The change of one goal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GoalChange {
    /// What happened.
    pub change: ChangeKind,
    /// The goal before (key), for every kind but `added`.
    pub before: Option<String>,
    /// The goal after (key), for `added`, `changed` and `unchanged`.
    pub after: Option<String>,
    /// Index of the goal before in the node's `goals_before`.
    pub before_index: Option<usize>,
    /// Index of the goal after in the node's `goals_after`.
    pub after_index: Option<usize>,
    /// The hypothesis changes (for `changed` and `unchanged`).
    pub hyps: Vec<HypChange>,
    /// The target change, when the target text differs.
    pub target: Option<TextChange>,
    /// The case tag change, when the tag differs.
    pub user_name: Option<TagChange>,
}

impl GoalChange {
    /// A change of kind `change` with no goal named on either side and no part changes; the
    /// other fields can be set afterwards.
    pub fn new(change: ChangeKind) -> Self {
        Self {
            change,
            before: None,
            after: None,
            before_index: None,
            after_index: None,
            hyps: Vec::new(),
            target: None,
            user_name: None,
        }
    }
}

/// The change of one hypothesis, by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HypChange {
    /// The hypothesis name.
    pub name: String,
    /// What happened (`added`, `changed` or `removed`).
    pub change: ChangeKind,
    /// The type before.
    pub before: Option<String>,
    /// The type after.
    pub after: Option<String>,
}

/// A text that changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TextChange {
    /// Before.
    pub before: String,
    /// After.
    pub after: String,
}

/// A case tag that changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TagChange {
    /// Before.
    pub before: Option<String>,
    /// After.
    pub after: Option<String>,
}
