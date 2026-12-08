//! The data the frontend returns: [`FileElab`] and its parts, and its options.

use super::admitted::{SorryUse, UnimplementedPart, UnverifiedProof};
use super::tactics::TacticDiagnostic;
use crate::admit::{AdmitReasons, AdmittedPart};
use crate::elab_decl::DeclElabError;
use crate::info_tree::InfoTree;
use crate::tactic::trace::DeclTrace;
use oxilean_kernel::{Expr, KernelError, Name};
use oxilean_parse::{ByteRange, Decl, LspRange, ParseError, PositionMap, Span, TacticBlock};
use std::time::Duration;

/// The kind of a parsed command, after the keyword it was written with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CommandKind {
    /// `theorem` / `lemma`.
    Theorem,
    /// `def`.
    Definition,
    /// `abbrev`.
    Abbrev,
    /// `opaque`.
    Opaque,
    /// `example`.
    Example,
    /// `axiom`.
    Axiom,
    /// `inductive`.
    Inductive,
    /// `structure`.
    Structure,
    /// `class`.
    Class,
    /// `class abbrev`.
    ClassAbbrev,
    /// `instance`.
    Instance,
    /// `namespace … end`.
    Namespace,
    /// `section … end`.
    Section,
    /// `variable`.
    Variable,
    /// `open`.
    Open,
    /// `import`.
    Import,
    /// `attribute [..] names`.
    Attribute,
    /// A `#check` / `#eval` / `#print` style command.
    HashCommand,
    /// `mutual … end`.
    Mutual,
    /// `deriving instance … for …`.
    Deriving,
    /// `notation` / `infix` / `prefix` / … .
    Notation,
    /// `universe`.
    Universe,
    /// `alias`.
    Alias,
    /// `include`.
    Include,
    /// `omit`.
    Omit,
}

impl CommandKind {
    /// The kind of `decl`: the kind of the declaration inside its wrappers (an attribute, a
    /// modifier or a doc comment changes neither the kind nor the name of a declaration).
    pub fn of(decl: &Decl) -> Self {
        let inner = inner_decl(decl);
        match inner {
            Decl::Theorem { .. } => CommandKind::Theorem,
            Decl::Definition { .. } if inner.is_example() => CommandKind::Example,
            Decl::Definition { .. } if inner.is_abbrev() => CommandKind::Abbrev,
            Decl::Definition { .. } | Decl::Axiom { .. } if inner.is_opaque() => {
                CommandKind::Opaque
            }
            Decl::Definition { .. } => CommandKind::Definition,
            Decl::Axiom { .. } => CommandKind::Axiom,
            Decl::Inductive { .. } => CommandKind::Inductive,
            Decl::Structure { .. } => CommandKind::Structure,
            Decl::ClassDecl { .. } => CommandKind::Class,
            Decl::ClassAbbrev { .. } => CommandKind::ClassAbbrev,
            Decl::InstanceDecl { .. } => CommandKind::Instance,
            Decl::Namespace { .. } => CommandKind::Namespace,
            Decl::SectionDecl { .. } => CommandKind::Section,
            Decl::Variable { .. } => CommandKind::Variable,
            Decl::Open { .. } => CommandKind::Open,
            Decl::Import { .. } => CommandKind::Import,
            // `inner_decl` has looked through the attributes of a declaration.
            Decl::Attribute { .. } | Decl::AttributeCommand { .. } => CommandKind::Attribute,
            Decl::Include { omit: false, .. } => CommandKind::Include,
            Decl::Include { omit: true, .. } => CommandKind::Omit,
            Decl::HashCmd { .. } => CommandKind::HashCommand,
            Decl::Mutual { .. } => CommandKind::Mutual,
            Decl::Derive { .. } => CommandKind::Deriving,
            Decl::NotationDecl { .. } => CommandKind::Notation,
            Decl::Universe { .. } => CommandKind::Universe,
            Decl::Alias { .. } => CommandKind::Alias,
        }
    }

    /// The keyword the command is written with (`"theorem"`, `"def"`, …; `"#command"` for a
    /// `#`-command, whose own keyword [`DeclElab::keyword`] gives).
    pub fn keyword(self) -> &'static str {
        match self {
            CommandKind::Theorem => "theorem",
            CommandKind::Definition => "def",
            CommandKind::Abbrev => "abbrev",
            CommandKind::Opaque => "opaque",
            CommandKind::Example => "example",
            CommandKind::Axiom => "axiom",
            CommandKind::Inductive => "inductive",
            CommandKind::Structure => "structure",
            CommandKind::Class => "class",
            CommandKind::ClassAbbrev => "class abbrev",
            CommandKind::Instance => "instance",
            CommandKind::Namespace => "namespace",
            CommandKind::Section => "section",
            CommandKind::Variable => "variable",
            CommandKind::Open => "open",
            CommandKind::Import => "import",
            CommandKind::Attribute => "attribute",
            CommandKind::HashCommand => "#command",
            CommandKind::Mutual => "mutual",
            CommandKind::Deriving => "deriving",
            CommandKind::Notation => "notation",
            CommandKind::Universe => "universe",
            CommandKind::Alias => "alias",
            CommandKind::Include => "include",
            CommandKind::Omit => "omit",
        }
    }
}

/// The declaration inside the attributes `@[..]` written before it (Lean's `declModifiers`:
/// a doc comment and the modifiers are already part of the declaration itself).
pub fn inner_decl(decl: &Decl) -> &Decl {
    match decl {
        Decl::Attribute { decl, .. } => inner_decl(&decl.value),
        other => other,
    }
}

/// What became of one parsed command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DeclStatus {
    /// Elaborated and accepted by the kernel, every part of it checked in full.
    Checked,
    /// Elaborated and accepted by the kernel, and added to the environment, with parts of its
    /// proof admitted (`sorryAx`) instead of checked: the reasons say why (the user's `sorry`,
    /// a failed proof admitted after its errors, a tactic proof without a proof term; see
    /// [`crate::admit`]). Its statement and every part that is not admitted were checked.
    Admitted(AdmitReasons),
    /// Elaborated; the kernel check was switched off ([`FrontendOptions::kernel_check`]).
    Elaborated,
    /// The elaborator rejected it.
    ElabError,
    /// The elaborator does not support this form ([`DeclElabError::Limit`]).
    Unsupported,
    /// Elaborated, but the kernel rejected it.
    KernelError,
    /// A command without a kernel declaration (a notation command: the parser has already
    /// applied it to the rest of the file).
    NoDeclaration,
    /// Not processed: an earlier error stopped the run ([`FrontendOptions::stop_at_first_error`]).
    NotReached,
}

/// One parsed command and what the frontend made of it.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct DeclElab {
    /// The name as written (`None` for an `example`, an anonymous `instance`, …).
    pub name: Option<String>,
    /// The name of the kernel declaration, once elaborated.
    pub kernel_name: Option<Name>,
    /// The kind of command.
    pub kind: CommandKind,
    /// Span of the whole command (character offsets, as the parser counts).
    pub span: Span,
    /// The same range in UTF-8 bytes.
    pub bytes: ByteRange,
    /// The same range as LSP positions (0-based lines, UTF-16 columns).
    pub range: LspRange,
    /// The elaborated type, once elaborated.
    pub ty: Option<Expr>,
    /// What became of the command.
    pub status: DeclStatus,
    /// Every `by` block of the command (including nested ones), in source order, with their
    /// per-tactic spans (see [`oxilean_parse::TacticBlock`]).
    pub tactic_blocks: Vec<TacticBlock>,
    /// The parsed command.
    pub surface: Decl,
    /// The traced tactic runs of the command's `by` blocks (every step with its goals before and
    /// after, or its error), when [`FrontendOptions::trace_tactics`] is on and the elaborator
    /// reached a block.
    pub trace: Option<DeclTrace>,
    /// The range Lean reports the declaration's own warnings at (its selection range): the name
    /// as written, or the keyword of a command without a name (`example`).
    pub name_bytes: Option<ByteRange>,
    /// The admitted parts of the declaration (each `sorry` and each admitted `by` block, with
    /// its reason and range), read off its final term; empty unless the status is
    /// [`DeclStatus::Admitted`].
    pub admitted: Vec<AdmittedPart>,
    /// The constants the declaration uses (directly) whose proofs, or proofs they depend on, the
    /// elaborator admitted (a failed or unverified proof, possibly of an earlier file sharing
    /// the environment). A command that promises verification fails on them
    /// ([`FileElab::first_blocker`]).
    pub unverified_deps: Vec<Name>,
    /// Wall-clock time of elaboration and kernel check (`None` when timing is off, and always on
    /// `wasm32`, which has no clock in `std`).
    pub elapsed: Option<Duration>,
    /// Whether Lean certainly does not add the declaration although OxiLean elaborated it: a
    /// definition Lean's compiler rejects as far as OxiLean can tell (its value uses a constant
    /// without executable code; see `frontend::compiler`), or a proof whose aborted `all_goals`
    /// dropped goals nothing proves (Lean's kernel: "declaration has metavariables"). A named
    /// outcome left out of the environment, so no binder is recorded for its name.
    pub(crate) left_out: bool,
}

impl DeclElab {
    /// The keyword the command is written with, as a header shows it: the kind's keyword
    /// ([`CommandKind::keyword`]), and for a `#`-command its own (`#check`, `#eval`, …).
    pub fn keyword(&self) -> String {
        match inner_decl(&self.surface) {
            Decl::HashCmd { cmd, .. } => format!("#{cmd}"),
            _ => self.kind.keyword().to_string(),
        }
    }
}

/// How serious a diagnostic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Severity {
    /// The command was rejected.
    Error,
    /// The command was accepted with a remark.
    Warning,
    /// Neither: an answer of a command (`#check e` prints `e : T`), or a `#`-command OxiLean
    /// does not run, named. Lean's `information`; it never fails a command.
    Information,
}

/// The error a diagnostic reports, as the stage that raised it returned it.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum DiagnosticCause {
    /// The parser rejected the text.
    Parse(ParseError),
    /// The elaborator rejected a command.
    Elaboration(DeclElabError),
    /// The kernel rejected an elaborated command.
    Kernel(KernelError),
    /// A tactic step failed (or is the named outcome `unsupported tactic: <name>`, or left
    /// goals unsolved); the diagnostic's range is the step's.
    Tactic(TacticDiagnostic),
    /// Lean's warning "declaration uses `sorry`" (a warning at the declaration's name).
    UsesSorry(SorryUse),
    /// A tactic proof ran to the end but the kernel did not check it: OxiLean's tactics build
    /// no proof terms yet (a warning at the declaration's name; no counterpart in Lean). A
    /// command that promises verification fails on it ([`FileElab::first_blocker`]).
    Unverified(UnverifiedProof),
    /// A placeholder stands for a term OxiLean cannot build yet (a warning at the declaration's
    /// name; no counterpart in Lean). A command that promises verification fails on it.
    Unimplemented(UnimplementedPart),
    /// The answer of a `#`-command, not a failure: what `#check e` prints (`e : T`), as Lean's
    /// information message at the command's keyword.
    Answer(String),
}

impl DiagnosticCause {
    /// The stage that raised it: `"parse"`, `"elaboration"`, `"kernel"`, `"tactic"`, `"sorry"`,
    /// `"unverified"` or `"unimplemented"`.
    pub fn stage(&self) -> &'static str {
        match self {
            DiagnosticCause::Parse(_) => "parse",
            DiagnosticCause::Elaboration(_) => "elaboration",
            DiagnosticCause::Kernel(_) => "kernel",
            DiagnosticCause::Tactic(_) => "tactic",
            DiagnosticCause::UsesSorry(_) => "sorry",
            DiagnosticCause::Unverified(_) => "unverified",
            DiagnosticCause::Unimplemented(_) => "unimplemented",
            DiagnosticCause::Answer(_) => "elaboration",
        }
    }
}

/// One diagnostic with its source range.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FrontendDiagnostic {
    /// How serious it is.
    pub severity: Severity,
    /// The error behind it.
    pub cause: DiagnosticCause,
    /// The surface text, final: what every consumer prints ([`crate::verdict::present`] made
    /// it from the blame and the error's own text).
    pub message: String,
    /// Index into [`FileElab::decls`] of the command it belongs to (`None` for a parse error,
    /// which belongs to no parsed command).
    pub decl: Option<usize>,
    /// The range it covers (character offsets).
    pub span: Span,
    /// The same range in UTF-8 bytes.
    pub bytes: ByteRange,
    /// The same range as LSP positions.
    pub range: LspRange,
    /// Whether the range is the precise place of the error (the expression it came from, or the
    /// parser's position) rather than the whole command it belongs to.
    pub precise: bool,
    /// Who the failure is charged to: the user (with the certificate that Lean reports it
    /// too), a limit of OxiLean, or the parser.
    pub blame: crate::verdict::Blame,
    /// Only [`crate::verdict::present`] builds a diagnostic.
    pub(crate) _seal: crate::verdict::Seal,
}

/// The result of elaborating one source text.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FileElab {
    /// Every parsed command, in source order.
    pub decls: Vec<DeclElab>,
    /// Every diagnostic, in the order they were raised (source order).
    pub diagnostics: Vec<FrontendDiagnostic>,
    /// The info tree: one `CommandInfo` root per parsed command, at the command's byte range.
    pub info_trees: Vec<InfoTree>,
    /// The position mapper of the source (char / byte / LSP conversions).
    pub positions: PositionMap,
    /// Whether [`FrontendOptions::stop_at_first_error`] stopped the run.
    pub stopped_early: bool,
    /// Wall-clock time of the whole run (`None` when timing is off or on `wasm32`).
    pub elapsed: Option<Duration>,
    /// Whether the info tree holds term information ([`FrontendOptions::term_info`] with
    /// [`FrontendOptions::info_tree`]).
    pub term_info: bool,
}

impl FileElab {
    /// Whether no diagnostic is an error. (A file can be free of errors and still fail a
    /// command that promises verification: see [`FileElab::first_blocker`].)
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    /// The first error, if any.
    pub fn first_error(&self) -> Option<&FrontendDiagnostic> {
        self.diagnostics
            .iter()
            .find(|d| d.severity == Severity::Error)
    }

    /// Number of commands with the given status.
    pub fn count(&self, status: DeclStatus) -> usize {
        self.decls.iter().filter(|d| d.status == status).count()
    }

    /// The commands whose range holds the byte offset `byte` (innermost last).
    pub fn decls_at_byte(&self, byte: usize) -> impl Iterator<Item = (usize, &DeclElab)> {
        self.decls.iter().enumerate().filter(move |(_, d)| {
            d.bytes.start <= byte && byte < d.bytes.end.max(d.bytes.start + 1)
        })
    }
}

/// One of the pipelines that existed before the frontend, whose quirks
/// [`FrontendOptions::legacy`] reproduces. Used by the equivalence recorders, which show that
/// each replaced copy gives the same results as before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LegacyPipeline {
    /// `oxilean check` (`commands::check_source`): a parse error whose text contains
    /// `end of file` ended the file without a diagnostic.
    Cli,
    /// The CLI build executor: the whole file was parsed first, and any parse error (other than
    /// `end of file`) failed the module before anything was elaborated.
    BuildStep,
    /// The LSP analysis path: a parse error containing `end of file` or `EOF` ended the file
    /// without a diagnostic.
    Lsp,
    /// `oxilake check`: every parse error ended the file silently.
    Oxilake,
    /// The WebAssembly `check`.
    Wasm,
}

impl LegacyPipeline {
    /// The texts that made a parse error count as the end of the file.
    pub(super) fn eof_markers(self) -> &'static [&'static str] {
        match self {
            LegacyPipeline::Cli | LegacyPipeline::BuildStep => &["end of file"],
            LegacyPipeline::Lsp => &["end of file", "EOF"],
            LegacyPipeline::Oxilake => &["end of file", "EOF", "Eof", "end of input"],
            LegacyPipeline::Wasm => &[],
        }
    }
}

/// How a parse error is handled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ParseErrorPolicy {
    /// Report it, skip one token and go on.
    ReportAndSkip,
    /// End the file silently.
    SilentStop,
}

/// Options of [`super::elaborate_source`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FrontendOptions {
    /// Stop at the first error (parse, elaboration or kernel), as `oxilean check` does. The
    /// commands after it get [`DeclStatus::NotReached`].
    pub stop_at_first_error: bool,
    /// Run the kernel check on every elaborated command.
    pub kernel_check: bool,
    /// Add every accepted command to the environment, so later commands can use it.
    pub add_to_environment: bool,
    /// Build the info tree.
    pub info_tree: bool,
    /// Measure wall-clock times (never on `wasm32`).
    pub timing: bool,
    /// Reproduce the quirks of one of the pipelines the frontend replaced (see
    /// [`LegacyPipeline`]); `None` for the frontend's own behaviour.
    pub legacy: Option<LegacyPipeline>,
    /// Record the tactic steps of every command ([`DeclElab::trace`]), report the failing steps
    /// as diagnostics at their ranges and put a `TacticInfo` node per step in the info tree. Off
    /// in the legacy pipelines, which had none of this.
    pub trace_tactics: bool,
    /// The main module's name, which labels every `sorry` term (Lean's `getMainModule`, see
    /// [`crate::admit::label`]); `None` for the anonymous module.
    pub module_name: Option<String>,
    /// Record term, binder and reference information in the info tree (with
    /// [`FrontendOptions::info_tree`]; see [`crate::info_tree::terms`]). Off by default: it costs
    /// time, and only the editor services read it.
    pub term_info: bool,
}

impl Default for FrontendOptions {
    fn default() -> Self {
        Self {
            stop_at_first_error: false,
            kernel_check: true,
            add_to_environment: true,
            info_tree: true,
            timing: true,
            legacy: None,
            trace_tactics: true,
            module_name: None,
            term_info: false,
        }
    }
}

impl FrontendOptions {
    /// The options `oxilean check` uses: stop at the first error.
    pub fn check_command() -> Self {
        Self {
            stop_at_first_error: true,
            ..Self::default()
        }
    }

    /// The options of one of the replaced pipelines, quirks included.
    pub fn legacy(pipeline: LegacyPipeline) -> Self {
        let base = Self {
            legacy: Some(pipeline),
            trace_tactics: false,
            ..Self::default()
        };
        match pipeline {
            LegacyPipeline::Cli | LegacyPipeline::BuildStep => Self {
                stop_at_first_error: true,
                ..base
            },
            LegacyPipeline::Lsp => base,
            LegacyPipeline::Oxilake => Self {
                stop_at_first_error: true,
                ..base
            },
            LegacyPipeline::Wasm => Self {
                kernel_check: false,
                add_to_environment: false,
                ..base
            },
        }
    }

    pub(super) fn parse_error_policy(&self) -> ParseErrorPolicy {
        match self.legacy {
            Some(LegacyPipeline::Oxilake) => ParseErrorPolicy::SilentStop,
            _ => ParseErrorPolicy::ReportAndSkip,
        }
    }
}
