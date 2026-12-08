//! The flow slots of a [`super::Block`]: the data-flow DAG of the term under the cursor, and the
//! effect-flow slot, which says why it carries no graph in this release.
//!
//! Both slots say by a named field which state holds (`state`), never by the absence of a field;
//! a client shows the state's reason and never guesses one. The node kinds, edge kinds and the
//! construction rules are defined in [`crate::flow`].

use super::types::{Diagnostic, Range};
use serde::{Deserialize, Serialize};

/// The data-flow slot: the graph of the term under the cursor, or why there is none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[non_exhaustive]
pub enum DataFlowSlot {
    /// The graph, and the node the cursor is in.
    Present {
        /// The graph.
        dag: DataFlowDag,
        /// The node the cursor is in.
        current: FlowCurrent,
    },
    /// The cursor is not on a term this view is for.
    NotApplicable {
        /// Why.
        reason: NotApplicableReason,
    },
    /// The cursor is on a term (or on text that should be one) that OxiLean cannot analyse.
    Unsupported {
        /// What is not supported (`command`, `declaration body`, `term of exact`, …).
        construct: String,
        /// Why.
        cause: UnsupportedCause,
        /// The message of the parser or the elaborator, when there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// The effect-flow slot (`do` code). This release has no effect-flow graph: OxiLean neither
/// parses `do` blocks in full nor elaborates them. The slot says which of the states holds at
/// the cursor; a later protocol version can add a `present` state with the graph, which a
/// receiver of this version decodes as [`EffectFlowSlot::Unknown`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[non_exhaustive]
pub enum EffectFlowSlot {
    /// No `do` block under the cursor ([`NotApplicableReason::NoDoBlock`]).
    NotApplicable {
        /// Why.
        reason: NotApplicableReason,
    },
    /// A `do` block is under the cursor and OxiLean does not elaborate `do` blocks
    /// ([`UnsupportedCause::DoNotElaborated`]), or the command under the cursor did not parse
    /// ([`UnsupportedCause::CommandNotParsed`], with the parser's message).
    Unsupported {
        /// What is not supported (`do`, `command`).
        construct: String,
        /// Why.
        cause: UnsupportedCause,
        /// The parser's message, when there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// Why a flow view does not apply at the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum NotApplicableReason {
    /// The declaration's proof is a tactic proof and the cursor is on no term argument of a
    /// tactic (data flow).
    TacticProof,
    /// No term under the cursor: a command without a term body (`structure`, `inductive`,
    /// `axiom`, `namespace`, `open`, …), or text outside every declaration (data flow).
    NoTermUnderCursor,
    /// No `do` block under the cursor (effect flow).
    NoDoBlock,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// Why OxiLean cannot analyse what is under the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UnsupportedCause {
    /// The command under the cursor did not parse; `message` is the parser's.
    CommandNotParsed,
    /// A `do` block is under the cursor: OxiLean does not elaborate `do` blocks yet.
    DoNotElaborated,
    /// The elaborator stopped before it reached the term; `message` is the declaration's first
    /// error.
    NotReachedByElaborator,
    /// The term is an argument of a tactic that OxiLean does not elaborate as a term (no term
    /// information was recorded for it).
    NoTermInformation,
    /// The file was elaborated without term information (`FrontendOptions::term_info` off).
    TermInfoNotRecorded,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// The node the cursor is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FlowCurrent {
    /// The innermost node whose range holds the cursor (`null` when none does: the cursor is
    /// between the parts of the term, or outside it).
    pub node: Option<usize>,
}

/// The data-flow DAG of one term: a declaration's body (with its parameters) or a term argument
/// of a tactic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DataFlowDag {
    /// What the graph is of.
    pub scope: FlowScope,
    /// The range of that term.
    pub range: Range,
    /// The nodes, `nodes[i].id == i`, in source order of their construct (parents before their
    /// parts).
    pub nodes: Vec<FlowNode>,
    /// The roots: nodes without a structural parent (the parameters, then the body).
    pub roots: Vec<usize>,
    /// Every edge (structural `part` edges, then `use` edges).
    pub edges: Vec<FlowEdge>,
    /// The error diagnostics of the declaration that lie in the term's range but in no node's
    /// range (a declaration-wide error such as an implicit argument that could not be
    /// determined).
    pub errors: Vec<Diagnostic>,
    /// Whether every root is complete and `errors` is empty.
    pub is_complete: bool,
}

impl DataFlowDag {
    /// The graph of `nodes` with `roots` and `edges`, over `range` in `scope`: no errors,
    /// complete; the other fields can be set afterwards.
    pub fn new(
        scope: FlowScope,
        range: Range,
        nodes: Vec<FlowNode>,
        roots: Vec<usize>,
        edges: Vec<FlowEdge>,
    ) -> Self {
        Self {
            scope,
            range,
            nodes,
            roots,
            edges,
            errors: Vec::new(),
            is_complete: true,
        }
    }
}

/// What a data-flow DAG is of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
#[non_exhaustive]
pub enum FlowScope {
    /// The body of the declaration (a term-mode proof or a definition), with its parameters.
    DeclarationBody,
    /// A term argument of a tactic (`exact`, `refine`, `apply`, `have … :=`, …).
    TacticTerm {
        /// The tactic's name.
        tactic: String,
    },
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// What a node stands for (the source construct; see [`crate::flow`] for the exact rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FlowNodeKind {
    /// A named value: a parameter of the declaration, a `let`, `have` or `suffices`, a
    /// destructuring `let`.
    Binding,
    /// One binder of a `fun` (a `fun x y => b` is two nested lambda nodes), or a
    /// pattern-matching `fun`.
    Lambda,
    /// An `if … then … else` or a `match`: its parts are the condition or the scrutinees and the
    /// branches.
    Branch,
    /// The condition of an `if`.
    Condition,
    /// An operand of a top-level `∧`, `∨`, `&&` or `||` of a condition.
    ConditionPart,
    /// A scrutinee of a `match`.
    MatchScrutinee,
    /// A value in result position: the term the declaration (or the tactic term) evaluates to,
    /// looking through `fun`, `let`, `have`, `suffices` and the branches of `if` and `match`.
    Result,
    /// Any other value: a `let` value, a `have` proof, an argument holding a nested construct,
    /// a `by` block inside a term, a `do` block.
    Other,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// One node of a data-flow DAG.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FlowNode {
    /// Dense id, equal to the index in [`DataFlowDag::nodes`].
    pub id: usize,
    /// What the node stands for.
    pub kind: FlowNodeKind,
    /// The source text of the construct, as written.
    pub text: String,
    /// Its range.
    pub range: Range,
    /// The name the node binds (binding and lambda nodes).
    pub binder: Option<FlowBinder>,
    /// The structural parent (the construct this node is a part of).
    pub parent: Option<usize>,
    /// The structural parts, in source order.
    pub children: Vec<usize>,
    /// The locals visible at the node, in context order, then the names the node itself binds
    /// (`introduced`).
    pub bindings: Vec<VisibleBinding>,
    /// The elaborated term, printed (`null` when it was not elaborated).
    pub expr: Option<String>,
    /// Its type, when the elaborator inferred it and it holds no unsolved metavariable.
    #[serde(rename = "type")]
    pub ty: Option<String>,
    /// The type the term was elaborated against, when there was one.
    pub expected: Option<String>,
    /// What the elaborator made of it.
    pub outcome: FlowOutcome,
    /// Whether the node and its parts are done: elaborated, no unsolved metavariable in the
    /// term or its type, no error inside its range, and every part complete.
    pub is_complete: bool,
    /// The error diagnostics inside its range.
    pub errors: Vec<Diagnostic>,
}

impl FlowNode {
    /// Node `id` of kind `kind` for `text` at `range`: no binder, parent, children or bindings,
    /// no printed value, type or expected type, elaborated and complete, without errors; the
    /// other fields can be set afterwards.
    pub fn new(id: usize, kind: FlowNodeKind, text: impl Into<String>, range: Range) -> Self {
        Self {
            id,
            kind,
            text: text.into(),
            range,
            binder: None,
            parent: None,
            children: Vec::new(),
            bindings: Vec::new(),
            expr: None,
            ty: None,
            expected: None,
            outcome: FlowOutcome::Elaborated,
            is_complete: true,
            errors: Vec::new(),
        }
    }
}

/// The name a binding or lambda node binds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FlowBinder {
    /// The name as written (the pattern's text for a destructuring `let`).
    pub name: String,
    /// The range of the name.
    pub range: Range,
    /// Its type, printed, when known and free of unsolved metavariables.
    #[serde(rename = "type")]
    pub ty: Option<String>,
    /// Where the name comes from.
    pub origin: BinderRole,
}

/// Where a bound name comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BinderRole {
    /// A parameter of the declaration (or a section variable it takes).
    Parameter,
    /// A `fun` binder.
    Fun,
    /// A `let`.
    Let,
    /// A `have` in a term.
    Have,
    /// A `suffices`.
    Suffices,
    /// A pattern variable.
    Pattern,
    /// A name a tactic bound (`intro h`): the input of a tactic term.
    Tactic,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// A local visible at a node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct VisibleBinding {
    /// Its name.
    pub name: String,
    /// Its type, printed, when known (`null` when no binder records it or it holds an unsolved
    /// metavariable).
    #[serde(rename = "type")]
    pub ty: Option<String>,
    /// Whether the node itself binds it.
    pub introduced: bool,
}

impl VisibleBinding {
    /// The binding `name` of type `ty` (`None`: not known), `introduced` at its node or not.
    pub fn new(name: impl Into<String>, ty: Option<String>, introduced: bool) -> Self {
        Self {
            name: name.into(),
            ty,
            introduced,
        }
    }
}

/// What the elaborator made of a node's term.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
#[non_exhaustive]
pub enum FlowOutcome {
    /// Elaborated (see `expr`, `type`, `expected`).
    Elaborated,
    /// The elaborator stopped at it: the construct's form and the error. Its parts after the
    /// failure were not reached and have no nodes.
    NotElaborated {
        /// The surface form (`if`, `match`, `app`, `fun`, …).
        form: String,
        /// The elaborator's error.
        cause: String,
    },
    /// A binder of a construct whose term record is its enclosing node's (the second binder of
    /// `fun x y => …`): elaborated as part of it.
    PartOfEnclosing,
    /// A `by` block inside a term: its steps are in the proof view.
    TacticBlock,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// One edge of a data-flow DAG.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FlowEdge {
    /// Source node.
    pub from: usize,
    /// Target node.
    pub to: usize,
    /// What the edge means.
    pub kind: FlowEdgeKind,
    /// The label: the part's role (`value`, `body`, `if`, `then`, `else`, `match`, the
    /// alternative's patterns, `arg 2`, …) or, for a use, the binder's name.
    pub label: String,
    /// The order among the edges leaving `from` (0 first): parts in source order, then uses.
    pub order: usize,
    /// For a use edge: how often the name is used inside `to` (outside the parts of `to` that
    /// are nodes of their own). 1 for a part edge.
    pub uses: usize,
}

impl FlowEdge {
    /// The edge `from` → `to` of kind `kind` labelled `label`: order 0, one use; the other
    /// fields can be set afterwards.
    pub fn new(from: usize, to: usize, kind: FlowEdgeKind, label: impl Into<String>) -> Self {
        Self {
            from,
            to,
            kind,
            label: label.into(),
            order: 0,
            uses: 1,
        }
    }
}

/// What an edge means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FlowEdgeKind {
    /// `from` is a construct and `to` one of its parts (its range lies inside `from`'s).
    Part,
    /// `from` binds a name that `to` uses: one edge per binding and using node.
    Use,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

impl DataFlowDag {
    /// The node `id` (ids are indices: no search).
    pub fn node(&self, id: usize) -> Option<&FlowNode> {
        self.nodes.get(id)
    }

    /// The number of edges leaving `id` (the box title's `n→` mark when more than one).
    pub fn out_degree(&self, id: usize) -> usize {
        self.edges.iter().filter(|e| e.from == id).count()
    }
}

impl NotApplicableReason {
    /// The reason in words, as a client shows it.
    pub fn describe(self) -> &'static str {
        match self {
            NotApplicableReason::TacticProof => {
                "tactic proof (move the cursor onto a term argument of a tactic, or use modes 1-3)"
            }
            NotApplicableReason::NoTermUnderCursor => "no term under the cursor",
            NotApplicableReason::NoDoBlock => "no `do` block under the cursor",
            NotApplicableReason::Unknown => "a reason this program does not know (newer server)",
        }
    }
}

impl UnsupportedCause {
    /// The cause in words, as a client shows it.
    pub fn describe(self) -> &'static str {
        match self {
            UnsupportedCause::CommandNotParsed => "the command did not parse",
            UnsupportedCause::DoNotElaborated => "OxiLean does not elaborate `do` blocks yet",
            UnsupportedCause::NotReachedByElaborator => "the elaborator did not reach it",
            UnsupportedCause::NoTermInformation => {
                "OxiLean records no term information for it (it is not elaborated as a term)"
            }
            UnsupportedCause::TermInfoNotRecorded => {
                "the file was elaborated without term information"
            }
            UnsupportedCause::Unknown => "a cause this program does not know (newer server)",
        }
    }
}

fn unsupported_text(
    view: &str,
    construct: &str,
    cause: UnsupportedCause,
    message: &Option<String>,
) -> String {
    match message {
        Some(m) => format!(
            "{view}: unsupported: {construct}: {} ({m})",
            cause.describe()
        ),
        None => format!("{view}: unsupported: {construct}: {}", cause.describe()),
    }
}

impl DataFlowSlot {
    /// The named state in words, for a slot without a graph (`None` for `present`).
    pub fn message(&self) -> Option<String> {
        match self {
            DataFlowSlot::Present { .. } => None,
            DataFlowSlot::NotApplicable { reason } => {
                Some(format!("data flow: not applicable: {}", reason.describe()))
            }
            DataFlowSlot::Unsupported {
                construct,
                cause,
                message,
            } => Some(unsupported_text("data flow", construct, *cause, message)),
            DataFlowSlot::Unknown => Some(
                "data flow: a state this program does not know (the server is newer)".to_string(),
            ),
        }
    }
}

impl EffectFlowSlot {
    /// The named state in words.
    pub fn message(&self) -> String {
        match self {
            EffectFlowSlot::NotApplicable { reason } => {
                format!("effect flow: not applicable: {}", reason.describe())
            }
            EffectFlowSlot::Unsupported {
                construct,
                cause,
                message,
            } => unsupported_text("effect flow", construct, *cause, message),
            EffectFlowSlot::Unknown => {
                "effect flow: a state this program does not know (the server is newer)".to_string()
            }
        }
    }
}
