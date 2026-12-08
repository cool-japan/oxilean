//! The building blocks of the protocol: positions, ranges, goals, diagnostics, statuses.
//!
//! Every type serializes in `snake_case` (field names and enum values), the casing of the whole
//! protocol.

use serde::{Deserialize, Serialize};

/// A position in a source file: 0-based line and UTF-16 column (the LSP convention), plus the
/// UTF-8 byte offset.
///
/// The server always fills `byte`. A client may leave it out (`Navigate`, `SetCursor`); the
/// server then computes it from `line` and `character`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Position {
    /// 0-based line.
    pub line: u32,
    /// 0-based column in UTF-16 code units.
    pub character: u32,
    /// UTF-8 byte offset into the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byte: Option<usize>,
}

impl Position {
    /// A position with its byte offset (`None`: not known).
    pub fn new(line: u32, character: u32, byte: Option<usize>) -> Self {
        Self {
            line,
            character,
            byte,
        }
    }

    /// A position without its byte offset.
    pub fn lsp(line: u32, character: u32) -> Self {
        Self {
            line,
            character,
            byte: None,
        }
    }
}

/// A half-open range `[start, end)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Range {
    /// First position inside the range.
    pub start: Position,
    /// First position after the range.
    pub end: Position,
}

impl Range {
    /// The range `[start, end)`.
    pub fn new(start: Position, end: Position) -> Self {
        Self { start, end }
    }
}

/// One hypothesis line of a goal: consecutive hypotheses with the same type share a line
/// (`p q r : Prop`), as Lean prints them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Hypothesis {
    /// The names, in order (inaccessible names end in `✝`).
    pub names: Vec<String>,
    /// The type, printed.
    #[serde(rename = "type")]
    pub ty: String,
    /// The value of a `let` hypothesis, printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl Hypothesis {
    /// The hypotheses `names` of type `ty`, without a value.
    pub fn new(names: Vec<String>, ty: impl Into<String>) -> Self {
        Self {
            names,
            ty: ty.into(),
            value: None,
        }
    }
}

/// A goal as the infoview shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Goal {
    /// The stable key of the goal (`decl@path#run/index`, `^` after the path for the goal a `by`
    /// block starts from). The same key is the same goal, across steps and re-elaborations.
    pub key: String,
    /// The key of the goal this one came from.
    pub parent: Option<String>,
    /// The case tag (`left`, `inl`, `succ`, `refine_1`), or `null`.
    pub user_name: Option<String>,
    /// The hypothesis names in display order (one per hypothesis).
    pub hyp_names: Vec<String>,
    /// The hypothesis lines.
    pub hyps: Vec<Hypothesis>,
    /// The target (the type after `⊢`), printed.
    pub target: String,
    /// The whole goal as Lean's `$/lean/plainGoal` prints one.
    pub pretty: String,
    /// Whether the target is spelled as Lean spells it by construction (only local names and
    /// the logical connectives); other targets may differ from Lean in notation.
    pub printers_agree: bool,
}

impl Goal {
    /// The goal `key` with target `target`: no parent, no tag, no hypotheses, no pretty form
    /// (`pretty` empty), the printers agreeing; the other fields can be set afterwards.
    pub fn new(key: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            parent: None,
            user_name: None,
            hyp_names: Vec::new(),
            hyps: Vec::new(),
            target: target.into(),
            pretty: String::new(),
            printers_agree: true,
        }
    }
}

/// How serious a diagnostic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Severity {
    /// The command was rejected (or a tactic failed).
    Error,
    /// The command was accepted with a remark.
    Warning,
    /// An answer, not a remark on the text: what `#check e` prints (`e : T`), or the sentence
    /// that OxiLean does not run a `#`-command. Never makes a command fail.
    Information,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// The stage that raised a diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Stage {
    /// The parser rejected the text.
    Parse,
    /// The elaborator rejected a command.
    Elaboration,
    /// The kernel rejected an elaborated command.
    Kernel,
    /// A tactic step failed, is unsupported, or left goals unsolved.
    Tactic,
    /// Lean's warning "declaration uses `sorry`".
    Sorry,
    /// A tactic proof ran to the end, but no proof term was built, so the kernel did not check
    /// it (OxiLean's own diagnostic).
    Unverified,
    /// A placeholder stands for a term OxiLean cannot build yet (OxiLean's own diagnostic).
    Unimplemented,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// Why a tactic step failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum StepErrorKind {
    /// The tactic ran and failed.
    Failed,
    /// OxiLean does not implement the tactic: the named outcome `unsupported tactic: <name>`.
    Unsupported {
        /// The tactic's name.
        tactic: String,
    },
    /// Goals were left where the step must close them.
    UnsolvedGoals,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// The error of a failed tactic step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct StepError {
    /// What failed.
    #[serde(flatten)]
    pub kind: StepErrorKind,
    /// The message.
    pub message: String,
    /// Whether the error is reported as a diagnostic (failures caught by `first`, `try`,
    /// `repeat` or `any_goals` are not).
    pub reported: bool,
}

/// The tactic step a diagnostic belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TacticRef {
    /// The step's node id in the declaration's proof DAG.
    pub node: usize,
    /// The written path of the step's tactic.
    pub path: Option<Vec<usize>>,
    /// The step's tactic name.
    pub tactic: String,
    /// The error.
    pub error: StepError,
}

/// One diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Diagnostic {
    /// How serious it is.
    pub severity: Severity,
    /// The stage that raised it.
    pub stage: Stage,
    /// The message.
    pub message: String,
    /// The range it covers.
    pub range: Range,
    /// The index of the declaration it belongs to in the outline (`null` for a parse error,
    /// which belongs to no parsed declaration).
    pub decl: Option<usize>,
    /// Whether the range is the precise place of the error rather than the whole declaration.
    pub precise: bool,
    /// The tactic step, for a diagnostic of stage `tactic`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tactic: Option<TacticRef>,
}

impl Diagnostic {
    /// A diagnostic of no declaration (`decl` `None`), with a precise range and no tactic; the
    /// other fields can be set afterwards.
    pub fn new(severity: Severity, stage: Stage, message: impl Into<String>, range: Range) -> Self {
        Self {
            severity,
            stage,
            message: message.into(),
            range,
            decl: None,
            precise: true,
            tactic: None,
        }
    }
}

/// What became of a declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
#[non_exhaustive]
pub enum DeclStatus {
    /// Elaborated and accepted by the kernel, checked in full.
    Checked,
    /// Accepted by the kernel with parts of its proof admitted; the flags say why.
    Admitted {
        /// The user wrote `sorry`.
        user_sorry: bool,
        /// A proof failed and was admitted after its errors.
        proof_failed: bool,
        /// A tactic proof ran to the end without a proof term.
        without_term: bool,
        /// A term failed to elaborate; its error is reported and it is a synthetic sorry.
        #[serde(default)]
        elab_error: bool,
        /// A placeholder stands for a term OxiLean cannot build yet.
        #[serde(default)]
        unimplemented: bool,
        /// A `by` block was stopped by the named outcome "unsupported" (a tactic OxiLean does
        /// not implement, or a term that needs a construct it does not elaborate yet) and no
        /// step failed. Left out of the JSON when false (older messages have no such key).
        #[serde(default, skip_serializing_if = "is_false")]
        unsupported_tactic: bool,
    },
    /// Elaborated; the kernel check was off.
    Elaborated,
    /// The elaborator rejected it.
    ElabError,
    /// The elaborator does not support this form.
    Unsupported,
    /// Elaborated, but the kernel rejected it.
    KernelError,
    /// A command without a kernel declaration (`namespace`, `notation`, …).
    NoDeclaration,
    /// Not processed: an earlier error stopped the run.
    NotReached,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// How a binder is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BinderKind {
    /// `(x : α)`.
    Explicit,
    /// `{x : α}`.
    Implicit,
    /// `[inst : C α]`.
    Instance,
    /// `⦃x : α⦄`.
    StrictImplicit,
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// One parameter of a declaration, as written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Binder {
    /// The name.
    pub name: String,
    /// How it is written.
    pub binder: BinderKind,
    /// The type as written, when one is written.
    #[serde(rename = "type")]
    pub ty: Option<String>,
}

/// The input and output of a declaration: its parameters and its type, as written, and as
/// elaborated.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Signature {
    /// The parameters written between the name and the colon.
    pub binders: Vec<Binder>,
    /// The type (statement) as written, when one is written.
    #[serde(rename = "type")]
    pub ty: Option<String>,
    /// The header as the elaborator saw it (omitted when the file was elaborated without term
    /// information, or for a command without a header).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elaborated: Option<ElaboratedSignature>,
}

/// The header of a declaration as elaborated, printed by the readable printer of the infoview.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ElaboratedSignature {
    /// Every parameter type and the result type elaborated.
    Elaborated {
        /// The parameters, in order (one per name: `(a b : Nat)` is two).
        binders: Vec<ElaboratedBinder>,
        /// The result type (the type after the colon), when one is written.
        #[serde(rename = "type")]
        ty: Option<String>,
    },
    /// The elaborator stopped in the header: the first error there.
    NotElaborated {
        /// The elaborator's error.
        cause: String,
    },
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

/// One parameter of an elaborated header.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ElaboratedBinder {
    /// The name.
    pub name: String,
    /// The elaborated type, printed.
    #[serde(rename = "type")]
    pub ty: String,
}

/// Whether `b` is false (a flag left out of the JSON when it is not set).
fn is_false(b: &bool) -> bool {
    !*b
}
