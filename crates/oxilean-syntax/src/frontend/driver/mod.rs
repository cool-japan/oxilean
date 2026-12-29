//! **The driver of mode N** ([`Frontend`]): a `.lean` file read from its text alone, command by
//! command, each parsed in the state the commands before it left (the loop of
//! `Lean/Elab/Frontend.lean:64-82` and `Lean/Language/Lean.lean:593-601`: parse a command with
//! the head scope's options, namespace and open declarations over the environment, elaborate it,
//! parse the next).
//!
//! What a command does to the state the parser reads (its **effect**) is computed by:
//!
//! * the context tracker ([`ContextTracker::elaborate_with`]): scopes, options, namespaces, open
//!   declarations, and, through its [`ScopeObserver`], the scope operations in Lean's order,
//!   which the driver applies to the parser extension's state stack
//!   ([`ParserStateStack`](crate::env::stack::ParserStateStack): `pushScope`, `popScope`, `activateScoped`, `setDelimitsLocal`);
//! * the command handlers ([`Registry::all_with_parser`], tasks 4.1 to 4.5) at every command the tracker does not
//!   take apart: their registrations enter the stack (`addCore`: global, scoped, local), their
//!   categories every level, their constants the file's constants.
//!
//! A command no handler takes and the tracker does not elaborate (a declaration without parser
//! attributes, `#check`, `theorem`, …) is classified (design W11, M2):
//!
//! 1. its kind is not one the file registered, so the parser that read it is one of the
//!    imports' (crate-private module `frontend::cmdkinds`, step S4c): a kind of the toolchain
//!    (`data/core.cmdkinds.jsonl` and the toolchain's parser records) takes its decision from the
//!    crate-private table `frontend::decisions` (step S4f, findings A-F2 to A-F4, A-F8, A-F9: a
//!    toolchain kind without a handler is not without effect by default): followed by the tracker
//!    or a handler, a carrier whose carried command the tracker elaborates in place
//!    ([`crate::env::CommandExpander::carried`]), without parser effect by its Lean source,
//!    Lean's "elaboration function … has not been implemented" (Lake's DSL outside the `lake`
//!    binary), a code runner (`#eval`, `run_cmd`, …: [`StateGapCause::ElabCommandEffectUnknown`]
//!    unless the caller's measured list names the kind), a toolchain macro the port does not
//!    expand ([`StateGapCause::MacroNotExpanded`]), or a named gap; a kind an imported module registered takes the rules the imports export (the
//!    summaries' `command_rules`): the newest macro of an import in force (a scoped one only
//!    where its namespace is active, and then newer than every global one: `activateScoped`
//!    puts its entries on top), when it is the template of a `macro` command (recorded in the
//!    summary, [`crate::command::cmd_macro::TemplateRecord`]; Aesop's
//!    `declare_aesop_exception`), expands the command, and the tracker elaborates the expansion
//!    in its place; any other macro of an import (`macro_rules`, `notation`, scoped macros
//!    of two namespaces; Lean code, which is user code in force at the header already:
//!    Mathlib's `lemma`) is [`StateGapCause::MacroNotExpanded`], an elaborator of an import
//!    [`StateGapCause::ElabCommandEffectUnknown`] unless the measured list names the kind
//!    ([`Frontend::with_measured_no_effect`]), no rule at all Lean's error "elaboration function
//!    for `k` has not been implemented" with the state known; a rule of an import for a toolchain
//!    kind (`elabCommand` tries it before the toolchain's), a summary that does not record its
//!    rules, or a kind no module of the closure registers is a named gap too. The file's own
//!    rules for such a kind (`macro_rules`, `elab_rules`, `@[command_elab k]`, `@[macro k]`, the
//!    names resolved as `syntaxNodeKindOfAttrParam` does), or one whose kind the port cannot
//!    name, give [`StateGapCause::ElabCommandEffectUnknown`] (`elabCommand` tries those first),
//!    also for a command a handler or the tracker would take;
//! 2. its kind is registered by the file (an imported module cannot have rules for it), and
//!    the file declared no macro and no elaborator for it (no `macro_rules`, `elab_rules`,
//!    elaborator attribute; `syntax` or a parser attribute alone): Lean's error "elaboration
//!    function for `k` has not been implemented" (`elabCommand`), no effect, the state stays
//!    known;
//! 3. its only rule is the template of a `macro` command whose right-hand side is a quotation:
//!    the tracker expands it ([`crate::command::cmd_macro`], the macro step of `elabCommand`
//!    through [`crate::env::CommandExpander`]) and elaborates the expansion in its place: its
//!    scopes, declarations and registrations are the command's effect (step S2b);
//! 4. any other own kind: a macro the port does not instantiate (Lean code in the right-hand
//!    side, `notation`, several rules) is [`StateGapCause::MacroNotExpanded`], an elaborator
//!    (`elab`, `elab_rules`, `macro_rules` of its own, an attribute) is
//!    [`StateGapCause::ElabCommandEffectUnknown`].
//!
//! A command of a kind the port follows by hand for a module outside the toolchain
//! (Batteries' `alias`, `scoped[NS]`, …) is the ported one only when that module registered the
//! kind (crate-private module `frontend::ported`, finding A-F5 of the S4b review); otherwise
//! the rules above apply, and a kind the tracker takes apart is
//! [`StateGapCause::ElabCommandEffectUnknown`].
//!
//! The driver never stops early (decision O3): after a command whose effect is not known, every
//! later command is still parsed, and [`FrontendState::unknown`] carries the first cause to the
//! end of the file.

mod attr_code;
mod effects;
mod expansions;
#[cfg(feature = "instrument-faults")]
mod faults;
pub(crate) mod kinds;
mod plain_checks;
mod template_site;

use super::cache::HeaderStateCache;
use super::cmdkinds::ImportedClass;
use super::export::ExportContext;
use super::exporting::{is_private_name, ExportView};
use super::header::{HeaderIssue, HeaderState};
use super::imports::HeaderSyntax;
use super::layered::ModuleSource;
use super::meta_marks;
use super::rules::{KindRule, OwnElaboration, OwnRules};
use super::state::{
    AssumedUserCode, FileConfig, FileParsers, FrontendState, HeaderGaps, StateGap, StateGapCause,
};
use super::summary::SummaryStatus;
use super::toolchain::Toolchain;
use super::FrontendError;
use crate::api::{
    is_terminal_command, CommandOutput, CommandParser, Effect, Message, ModuleFrontend,
};
use crate::command::cmd_macro::{no_elaborator_message, CommandMacro};
use crate::command::env::{entry_spec, insert_category, insert_registration, InFilePlace};
use crate::command::outcome::{CommandEffect, Outcome};
#[cfg(feature = "instrument-faults")]
use crate::command::pdef::vars::is_scope_kind;
use crate::command::pdef::vars::SectionVars;
use crate::command::pdef::FileConsts;
use crate::command::syntax_cmd::elaborated_exporting_in;
use crate::command::{ModuleContextEnv, Registry};
use crate::engine::EngineFrontend;
use crate::env::context::LeafMoment;
use crate::env::stack::BuildParser;
use crate::env::{
    CommandExpander, CommandScope, ContextTracker, Declarations, ElabStep, EntrySpec, EntryTier,
    LeanRegistration, Placed, ScopeObserver,
};
use crate::module::{crlf_to_lf, IrPhases};
use crate::name::Name;
use crate::parser::{InputContext, Parser, ParserConstError, ParserModuleContext};
use crate::syntax::{BytePos, Syntax};
use effects::Effects;
use expansions::Expansions;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// One command of a file.
#[derive(Clone, Debug)]
pub struct CommandStep {
    /// What the parser gave (tree, state, messages, engine gap).
    pub output: CommandOutput,
    /// `stx.getPos?` .. `stx.getTailPos?` (`None` for the end of input).
    pub range: Option<(BytePos, BytePos)>,
    /// The elaboration errors the effect predicts (an unknown namespace, a failing `end`, a
    /// handler's error), at the command's start.
    pub effect_messages: Vec<Message>,
    /// The snapshot for the next command.
    pub after: FrontendState,
}

/// The header of a file.
#[derive(Clone, Debug)]
pub struct HeaderStep {
    /// What the header parser gave.
    pub output: CommandOutput,
    /// Lean's message when the import failed (`processHeaderCore`), at the start of the header.
    pub header_messages: Vec<Message>,
    /// The snapshot for the first command.
    pub after: FrontendState,
}

/// A whole file.
#[derive(Clone, Debug)]
pub struct FileOutput {
    /// The header.
    pub header: HeaderStep,
    /// The commands, the terminal one last; none when the header has an error (an import
    /// failed: Lean processes no command then).
    pub commands: Vec<CommandStep>,
    /// The length in bytes of the text the positions refer to: the input after `crlf_to_lf`
    /// (`mkInputContext`), which is not the input's own length for a text with `\r\n`.
    pub text_len: usize,
}

impl FileOutput {
    /// A byte position of this output as an offset into the text, **clamped to the text length**.
    ///
    /// Positions are Lean's own, and Lean's `String.next` at the end of the text adds the size
    /// of the default character (one byte). So when the text ends inside an unterminated block
    /// comment or string literal, a command end, a message position and the range of the
    /// end-of-input command can be `text length + 1`: Lean reports the same line and column.
    /// A consumer that slices the text by a position must not use it as it is. The result is at
    /// most [`FileOutput::text_len`], and every position up to there lies on a character
    /// boundary of the text, so the result is one too. The text is the input after
    /// `crlf_to_lf` (`oxilean_syntax::module`), which `parse_file` reads.
    ///
    /// ```
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let text = "def a := 1\n/-";
    /// let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
    /// let first = &out.commands[0];
    /// // Lean's position is one byte past the end of the text ...
    /// assert_eq!(first.output.state.pos.byte_idx(), text.len() + 1);
    /// // ... and the clamped offset can be sliced by.
    /// let end = out.clamped_byte_offset(first.output.state.pos);
    /// assert_eq!(&text[..end], text);
    /// ```
    pub fn clamped_byte_offset(&self, pos: BytePos) -> usize {
        pos.byte_idx().min(self.text_len)
    }

    /// The end of command `index` (where the parser stopped), clamped as in
    /// [`FileOutput::clamped_byte_offset`]; `None` when there is no such command.
    ///
    /// ```
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let text = "def l := \"";
    /// let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
    /// let end = out.clamped_command_end(0).expect("a first command");
    /// assert!(end <= text.len() && text.is_char_boundary(end));
    /// assert_eq!(out.clamped_command_end(99), None);
    /// ```
    pub fn clamped_command_end(&self, index: usize) -> Option<usize> {
        self.commands
            .get(index)
            .map(|c| self.clamped_byte_offset(c.output.state.pos))
    }
}

#[cfg(feature = "instrument-faults")]
pub use faults::FrontendFault;

/// **The driver** (see the [module documentation](self)). Pure: the same arguments give the
/// same result.
pub struct Frontend {
    source: Arc<dyn ModuleSource>,
    header_cache: HeaderStateCache,
    registry: Registry,
    /// The command kinds a measurement says leave the parser state unchanged when Lean code
    /// outside the toolchain elaborates them ([`Frontend::with_measured_no_effect`]).
    measured_no_effect: Arc<std::collections::HashSet<Name>>,
    #[cfg(feature = "instrument-faults")]
    fault: Option<FrontendFault>,
    /// The caller's opt-in [`Frontend::assume_user_code`].
    assume_user_code: bool,
}

impl std::fmt::Debug for Frontend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frontend").finish_non_exhaustive()
    }
}

impl Frontend {
    /// The driver over the toolchain's shipped data.
    ///
    /// ```
    /// let frontend = oxilean_syntax::frontend::Frontend::toolchain().expect("shipped data");
    /// let out = frontend.parse_file("", &oxilean_syntax::frontend::FileConfig::plain("E.lean"));
    /// assert_eq!(out.commands.len(), 1); // the end of the input
    /// ```
    pub fn toolchain() -> Result<Frontend, FrontendError> {
        let source: Arc<dyn ModuleSource> = Toolchain::shipped()?;
        Ok(Frontend::new(source))
    }

    /// The driver over the modules of `source`: the toolchain, or summaries over it
    /// ([`super::layered::Layered`]), so that a file importing a summarized module is read with
    /// that module's exports in force.
    ///
    /// ```
    /// use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
    /// use oxilean_syntax::frontend::summary::{ModuleSummary, SummaryImport};
    /// use oxilean_syntax::frontend::toolchain::Toolchain;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::name::Name;
    /// use std::sync::Arc;
    ///
    /// let mut summary = ModuleSummary::new(Name::dotted("My.Base"), false);
    /// summary.imports.push(SummaryImport::plain(Name::dotted("Init")));
    /// summary.namespaces.push(Name::dotted("My"));
    /// // The module adds no macro and no elaborator (a summary that does not say leaves the
    /// // commands of its importers unknown), and no user code nor `by` default (a summary that
    /// // does not record them, or its hatches of text evaluation, leaves its importers' headers
    /// // `UserCodeNotRecorded`).
    /// summary.command_rules = Some(Vec::new());
    /// summary.user_code = Some(Vec::new());
    /// summary.auto_tactic_kinds = Some(Vec::new());
    /// summary.text_eval_hatches = Some(Vec::new());
    /// let toolchain = Toolchain::shipped().expect("shipped data");
    /// let source: Arc<dyn ModuleSource> =
    ///     Arc::new(Layered::new(toolchain, vec![summary]).expect("the summaries"));
    /// let frontend = Frontend::new(source);
    /// let out = frontend.parse_file("import My.Base\nopen My\n", &FileConfig::plain("Use.lean"));
    /// assert!(out.header.header_messages.is_empty());
    /// // `open My` names a namespace the summary exports: the state stays known.
    /// assert!(out.commands.iter().all(|c| c.output.messages.is_empty() && c.after.unknown.is_none()));
    /// ```
    pub fn new(source: Arc<dyn ModuleSource>) -> Frontend {
        Frontend {
            source,
            header_cache: HeaderStateCache::default(),
            registry: Registry::all_with_parser(),
            measured_no_effect: Arc::new(std::collections::HashSet::new()),
            #[cfg(feature = "instrument-faults")]
            fault: None,
            assume_user_code: false,
        }
    }

    /// **The opt-in status Assumed** (step S4j; S-U4 of the W11 user-code decision, D3.5),
    /// `false` by default. With `true`, a gap whose cause is user code
    /// ([`StateGapCause::UserCodeInForce`], [`StateGapCause::UserCodeRunAt`], or an import whose
    /// summary is [`SummaryStatus::Assumed`]) does not stop the reading: the driver records
    /// [`StateGapCause::UserCodeAssumed`] (the first such cause and how many it passed over) in
    /// [`FrontendState::unknown`] and computes on as if that code had left the parser state
    /// alone (the assumption in full, step S4v: user code left the parser's tables alone AND declared no name or namespace that a later conclusion of the port tests); [`FrontendState::status`] is then [`super::CommandStatus::Assumed`]. Any other
    /// gap (a command the port does not follow, an unported macro, a text evaluation that
    /// differs, a partial import, a summary without rule E's facts, ...) replaces the assumed
    /// cause where it appears: the first real gap wins, and the status is a gap from there.
    ///
    /// **What Assumed claims, and what it does not.** It claims that the state is the one
    /// Lean's toolchain code computes *if* the user code in force did nothing to the parser
    /// state, that is: user code left the parser's tables alone AND declared no name or namespace that a later conclusion of the port tests (an attribute of an imported module whose `add` declares
    /// `foo_gen` makes Lean refuse a later `syntax (name := foo_gen)` without touching any
    /// parser table; finding B-F7 of the check of S4t). The library has **not** shown that: user code can add tokens, parsers, aliases
    /// or change any table the parser reads (the decision's attack programs do). It names the
    /// code (the first entry and how many) so that the caller can decide to trust it; trusting
    /// it is the caller's decision. `unknown` is never `None` for it, so a caller that reads
    /// `unknown.is_none()` as known never takes an Assumed state for known.
    ///
    /// The computation is the same with and without the opt-in: only the recorded cause and
    /// [`super::summary::ModuleSummary::status`] differ. A summary made under the opt-in
    /// ([`super::summary::ModuleSummary::assumed_user_code`]) serves both readings: an
    /// importer without the opt-in reads its [`SummaryStatus::Assumed`] as
    /// [`StateGapCause::ImportedSummaryPartial`].
    ///
    /// ```
    /// use oxilean_syntax::frontend::{CommandStatus, FileConfig, Frontend, StateGapCause};
    /// let frontend = Frontend::toolchain().expect("shipped data").assume_user_code(true);
    /// let text = "@[term_elab foo] def f : Nat := 1\ndef g := 2\n#eval g\n";
    /// let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
    /// let CommandStatus::Assumed(gap) = out.commands[2].after.status() else {
    ///     panic!("assumed");
    /// };
    /// // The attribute registers user code (the first entry); `#eval` runs code (a second).
    /// assert!(matches!(gap.cause, StateGapCause::UserCodeAssumed { count: 2, .. }));
    /// assert_eq!(gap.command_index, Some(0));
    /// ```
    pub fn assume_user_code(mut self, assume: bool) -> Frontend {
        self.assume_user_code = assume;
        self
    }

    /// Whether the driver passes over user code ([`Frontend::assume_user_code`]).
    pub fn assumes_user_code(&self) -> bool {
        self.assume_user_code
    }

    /// The planted fault `AssumedCountedKnown` (step S4j).
    pub(super) fn assumed_counted_known(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::AssumedCountedKnown)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The driver with a measured list of command kinds whose elaboration by Lean code outside
    /// the toolchain (an `elab`, `elab_rules` or `@[command_elab]` of the file or of an imported
    /// module) leaves the parser state unchanged (design W11, M2 "Commands without a handler",
    /// case 3). A command of a kind the file defines with such an elaborator is otherwise the
    /// named gap [`StateGapCause::ElabCommandEffectUnknown`]; with the kind in this list its
    /// state stays known. The crate ships no such list: it is corpus-side data (for the pinned
    /// corpus, the kinds of every command the gold dump records with an empty `scoped_reason`),
    /// which a caller measures and gives here.
    ///
    /// **Under rule E (step S4i; user-code decision D3.2, last paragraph).** The answer speaks
    /// for the parser-state effect of one command that user code elaborates, and lifts exactly
    /// that command's gap `ElabCommandEffectUnknown`. It cannot discharge
    /// [`StateGapCause::UserCodeInForce`]: the elaborator of such a kind is itself a
    /// registration of user code in force (an `elab`, `elab_rules` or `@[command_elab]` of the
    /// file, case 3 / case 2, or of a module of the closure, at the importer's header), which
    /// is the earlier gap. Nor can it discharge [`StateGapCause::UserCodeRunAt`] (`#eval`,
    /// `run_cmd` and the other `kind … C` rows of the door table): only a per-run answer may
    /// (S-U5 of the decision, not built). So wherever the elaborator's registration is read
    /// (every summary this crate makes from source records it), the answer changes no first
    /// gap.
    ///
    /// **What it still discharges (step S4m, finding F1's question (c); step S4s).** Only
    /// `Effects::elab_effect` (`driver/effects.rs`) reads the list, for a kind elaborated by
    /// an `elab` / `elab_rules` / `@[command_elab]` of the file (`OwnElaboration` with a code
    /// rule) or of an import (`ImportedClass::Elab`). The elaborator's registration is user
    /// code in force from its own command or from the importer's header, so in a run without
    /// the opt-in the answer never makes a state known; under [`Frontend::assume_user_code`]
    /// it keeps such a command Assumed instead of the real gap `ElabCommandEffectUnknown`
    /// (evidence for the opt-in, like every answer since step S4m). The toolchain kind
    /// `Lean.Parser.Command.deriving` was the one route by which an answer still gave the
    /// status Known until step S4s: since then the command is decided by a rule of the text
    /// (the `Deriving` decision of `frontend::decisions`, the module documentation of
    /// `frontend::usercode`), whatever the list says.
    ///
    /// ```
    /// use oxilean_syntax::frontend::{FileConfig, Frontend, StateGapCause};
    /// use oxilean_syntax::name::Name;
    /// use std::collections::HashSet;
    /// use std::sync::Arc;
    /// let text = "import Lean\nelab \"#w11e\" : command => pure ()\n#w11e\n";
    /// let kinds: HashSet<Name> = [Name::mk_simple("command#w11e")].into_iter().collect();
    /// let measured = Frontend::toolchain()
    ///     .expect("shipped data")
    ///     .with_measured_no_effect(Arc::new(kinds));
    /// let out = measured.parse_file(text, &FileConfig::plain("M.lean"));
    /// // The `elab` command is user code in force from its own command on (rule E).
    /// let gap = out.commands[1].after.unknown.as_ref().expect("rule E");
    /// assert_eq!(gap.command_index, Some(0));
    /// assert!(matches!(gap.cause, StateGapCause::UserCodeInForce { .. }));
    /// ```
    pub fn with_measured_no_effect(
        mut self,
        kinds: Arc<std::collections::HashSet<Name>>,
    ) -> Frontend {
        self.measured_no_effect = kinds;
        self
    }

    /// The driver with `cache` for the states after a header (the default keeps
    /// [`super::cache::DEFAULT_CAPACITY`] states; a capacity of 0 files every header afresh).
    /// The cache never changes a result.
    pub fn with_header_cache(mut self, cache: HeaderStateCache) -> Frontend {
        self.header_cache = cache;
        self
    }

    /// The cache of the states after a header (what it did: [`HeaderStateCache::stats`]).
    pub fn header_cache(&self) -> &HeaderStateCache {
        &self.header_cache
    }

    /// The source of the imported modules.
    pub fn source(&self) -> &Arc<dyn ModuleSource> {
        &self.source
    }

    /// The driver with a planted fault ([`FrontendFault`]; gates' fault tests only).
    #[cfg(feature = "instrument-faults")]
    pub fn with_fault(mut self, fault: FrontendFault) -> Frontend {
        self.fault = Some(fault);
        self
    }

    fn faulty(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault.is_some()
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// Whether a command of `kind` is not the one its hand port follows
    /// ([`super::ported::rebound`]; never under the planted fault `PortedKindsUnbound`).
    fn rebound(&self, kind: &Name, state: &FrontendState) -> bool {
        #[cfg(feature = "instrument-faults")]
        if self.fault == Some(FrontendFault::PortedKindsUnbound) {
            return false;
        }
        super::ported::rebound(
            kind,
            &state.main_module,
            &state.own_kinds,
            &state.imported_rules,
        )
    }

    /// The planted fault `ImportedRulesIgnored`: every command kind the file did not register
    /// is taken as a toolchain command without a parser effect (the rule before step S4c).
    fn ignores_imported_rules(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::ImportedRulesIgnored)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted fault `GeneratedIdentsUnchecked`: what the port finds for an identifier of a
    /// macro's term is taken as Lean's.
    fn takes_generated_idents_as_found(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::GeneratedIdentsUnchecked)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn ignores_foreign_rules(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoForeignRules)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn ignores_meta_check(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoMetaCheck)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn ignores_meta_marks(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoMetaMarks)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn ignores_summary_marks(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoSummaryMarks)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn ignores_partial_imports(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoPartialImports)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted faults that keep the handlers' constants from the tracker.
    fn hides_handler_constants(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::HandlerConstantsHidden)
                || self.drops_generated_decls()
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn drops_generated_decls(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoGeneratedDecls)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn exports_local_entries(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::ExportLocalEntries)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The file's parser builder with the alias table `aliases`.
    fn file_parsers(&self, aliases: Arc<super::alias::AliasesInForce>) -> FileParsers {
        let parsers = FileParsers::with_aliases(self.source.clone(), aliases);
        #[cfg(feature = "instrument-faults")]
        if self.fault == Some(FrontendFault::ImportedEveryAlias) {
            return parsers.without_imported_compile();
        }
        parsers
    }

    fn ignores_alias_rule(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoAliasRule)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn ignores_own_visibility(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoOwnVisibility)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted fault `TextHatchIgnored`: values computed from text are taken for Lean's
    /// under every hatch (step S4h).
    pub(super) fn ignores_text_hatches(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::TextHatchIgnored)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted fault `UserCodeInForceIgnored` (step S4i): InForce taken as empty.
    pub(super) fn ignores_user_code(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::UserCodeInForceIgnored)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted fault `QuotParserDeclIgnored` (step S4k).
    fn ignores_quot_parser_decl(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::QuotParserDeclIgnored)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted fault `DoorKindIgnored` (step S4i): RunAt taken as empty.
    pub(super) fn ignores_doors(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::DoorKindIgnored)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    /// The planted faults `TemplateExemptionTooWide` (a rule with code taken as a template)
    /// and `TemplateWithDoorExempt` (a template whose right side holds a door taken as exempt).
    pub(super) fn template_faults(&self) -> (bool, bool) {
        #[cfg(feature = "instrument-faults")]
        {
            (
                self.fault == Some(FrontendFault::TemplateExemptionTooWide),
                self.fault == Some(FrontendFault::TemplateWithDoorExempt),
            )
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            (false, false)
        }
    }

    /// The planted faults [`FrontendFault::GeneratedNamesUnchecked`] and
    /// [`FrontendFault::GeneratedNamespacesUnchecked`] (step S4t): the conclusions of the class
    /// taken without the check.
    ///
    /// Step S4v: one fault per class of site or rule ([`FrontendFault::ReservedNamesUnchecked`]
    /// and the six after it) drops the hits of that class only.
    fn ignores_generated_doubt(&self, hit: &crate::env::generated::DoubtHit) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            use crate::env::generated::{AbsentSite, DoubtRule};
            match self.fault {
                Some(FrontendFault::GeneratedNamespacesUnchecked) => hit.namespace,
                Some(FrontendFault::GeneratedNamesUnchecked) => !hit.namespace,
                Some(FrontendFault::ReservedNamesUnchecked) => hit.rule == DoubtRule::Reserved,
                Some(FrontendFault::NumberSeparatorsUnchecked) => {
                    crate::env::decls::reserved_only_by_separators(&hit.name)
                }
                Some(FrontendFault::TouchedConstantsUnchecked) => hit.rule == DoubtRule::Touched,
                Some(FrontendFault::ShadowedFieldsUnchecked) => {
                    hit.rule == DoubtRule::InheritedField
                }
                Some(FrontendFault::PrivateFormUnchecked) => hit.rule == DoubtRule::PrivateForm,
                Some(FrontendFault::EqnCompanionUnchecked) => hit.rule == DoubtRule::EqnCompanion,
                Some(FrontendFault::RefusedHeaderUnchecked) => hit.rule == DoubtRule::RefusedHeader,
                Some(FrontendFault::RedeclaredUnchecked) => hit.rule == DoubtRule::Redeclared,
                Some(FrontendFault::ParserNameCandidatesUnchecked) => {
                    hit.site == AbsentSite::ParserName
                }
                Some(FrontendFault::KindNameLoopUnchecked) => hit.site == AbsentSite::KindName,
                Some(FrontendFault::ParserDefNameUnchecked) => hit.site == AbsentSite::ParserDef,
                Some(FrontendFault::OpenIdUnchecked) => hit.site == AbsentSite::OpenId,
                Some(FrontendFault::DeclarationMembersUnchecked) => {
                    hit.site == AbsentSite::Declaration
                }
                _ => false,
            }
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            let _ = hit;
            false
        }
    }

    fn ignores_exporting(&self) -> bool {
        #[cfg(feature = "instrument-faults")]
        {
            self.fault == Some(FrontendFault::NoExporting)
        }
        #[cfg(not(feature = "instrument-faults"))]
        {
            false
        }
    }

    fn engine(&self, max_depth: usize) -> EngineFrontend {
        self.source
            .toolchain()
            .frontend()
            .clone()
            .with_max_depth(max_depth)
    }

    /// The header: parsed, its imports loaded (`processHeader`), the first snapshot.
    ///
    /// ```
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::parser::InputContext;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let input = InputContext::new("import Lean.Parser\n", "A.lean");
    /// let step = frontend.header(&input, &FileConfig::plain("A.lean"));
    /// assert!(step.header_messages.is_empty() && step.after.unknown.is_none());
    /// ```
    pub fn header(&self, input: &InputContext, config: &FileConfig) -> HeaderStep {
        let output = self.engine(config.max_depth).parse_header(input);
        self.header_of(input, config, output)
    }

    fn header_of(
        &self,
        input: &InputContext,
        config: &FileConfig,
        output: CommandOutput,
    ) -> HeaderStep {
        let syntax = HeaderSyntax::read(&output.syntax);
        #[cfg(feature = "instrument-faults")]
        let state = HeaderState::build_cached_with_fault(
            &*self.source,
            &syntax,
            config.main_module.clone(),
            &self.header_cache,
            match self.fault {
                Some(FrontendFault::ImportedEveryAlias) => {
                    Some(super::header::HeaderFault::ImportedEveryAlias)
                }
                Some(FrontendFault::GraphModulesCertain) => {
                    Some(super::header::HeaderFault::GraphModulesCertain)
                }
                _ => None,
            },
        );
        #[cfg(not(feature = "instrument-faults"))]
        let state = HeaderState::build_cached(
            &*self.source,
            &syntax,
            config.main_module.clone(),
            &self.header_cache,
        );
        let start = output.syntax.get_pos(false).unwrap_or(BytePos::ZERO);
        let mut header_messages = Vec::new();
        let mut gaps = HeaderGaps::new(self.assumes_user_code());
        for issue in &state.issues {
            match issue {
                HeaderIssue::ParserNotBuilt(_) | HeaderIssue::Data(_) => {
                    gaps.gap(StateGapCause::HeaderNotKnown(issue.message()));
                }
                _ => header_messages.push(Message::error(
                    input.file_name(),
                    input.file_map(),
                    start,
                    None,
                    issue.message(),
                )),
            }
        }
        // The entries of user code of the imports in force in this file (step S4h; named before a partial summary of
        // the closure, which an entry in force makes a gap whatever the summary holds): the
        // initializers that run here (`runInitAttrForMod`, `Lean/Compiler/InitAttr.lean`, lines
        // 195-233; the rule of [`super::alias::alias_in_force`]) and that the port does not
        // follow, and the functions the initializers that run here store, in Lean's order.
        let in_server = config
            .options
            .get_bool(&super::alias::in_server_option(), false);
        // Every entry in force, in Lean's import order (the first names the gap; under
        // [`Frontend::assume_user_code`] all of them are counted).
        let in_force: Vec<super::summary::UserCodeEntry> = state
            .order
            .modules()
            .iter()
            .flat_map(|m| {
                let Some(summary) = self.source.summary(&m.module) else {
                    return Vec::new();
                };
                // No caller's answer lifts an entry (step S4m, finding F1 of the final check of
                // S4l; the correction of 2026-12-11 to D5 of the user-code decision): real Lean
                // cannot enumerate what an initializer left running (a task it started, a
                // runtime global that is not a reference), so no probe record shows that nothing
                // is in force. Every entry of a module whose initializers run here stays.
                summary
                    .user_code
                    .iter()
                    .flatten()
                    // An initializer's entry runs where Lean runs the module's initializers; an
                    // entry of step S4i (an attribute application, a rule, a deriving handler, a
                    // declaration form) is in the module's environment in every importer.
                    .filter(|u| {
                        !u.entry.is_initializer_entry()
                            || super::alias::alias_in_force(m, Some(u.meta), in_server)
                                != Some(false)
                    })
                    .map(|u| u.entry.clone())
                    .collect()
            })
            .collect();
        let ignored = self.ignores_user_code();
        if !ignored {
            for entry in in_force {
                gaps.gap(StateGapCause::UserCodeInForce { entry });
            }
        }
        // A module of the closure outside the toolchain whose summary does not record rule E's
        // facts (`user_code` or `auto_tactic_kinds` is `None`): the port cannot tell whether
        // user code is in force there, so it is a gap (D3.2: what the driver cannot tell is a
        // registration; the precedent is `command_rules: None`, `cmdkinds::ImportedRules`).
        if !ignored && !self.ignores_doors() {
            let unrecorded = state.order.modules().iter().find_map(|m| {
                if self.source.is_toolchain_module(&m.module) {
                    return None;
                }
                // A module of the closure outside the toolchain without a summary records
                // nothing either (step S4l, entry 6; finding B-F4).
                let Some(summary) = self.source.summary(&m.module) else {
                    return Some(m.module.clone());
                };
                // `text_eval_hatches: None` is "not recorded" too (finding R2A-N1 of the
                // second review): the port's writer always writes it for a module it read.
                (summary.user_code.is_none()
                    || summary.auto_tactic_kinds.is_none()
                    || summary.text_eval_hatches.is_none())
                .then(|| m.module.clone())
            });
            if let Some(module) = unrecorded {
                gaps.gap(StateGapCause::UserCodeNotRecorded { module });
            }
        }
        // The tactic kinds of the closure's `by` defaults (step S4i, RunAt): a door among them
        // runs at a use site whose tree does not show it; the port takes every command of
        // the file as such a use (a superset of the commands that elaborate terms).
        if !self.ignores_doors() {
            let door = state.order.modules().iter().find_map(|m| {
                let summary = self.source.summary(&m.module)?;
                summary
                    .auto_tactic_kinds
                    .iter()
                    .flatten()
                    .find(|k| super::usercode::is_door_kind(k))
                    .cloned()
            });
            if let Some(kind) = door {
                gaps.gap(StateGapCause::UserCodeRunAt { kind });
            }
        }
        // The hatches of text evaluation of the closure (step S4h, S-U0), and the first module
        // whose own text-evaluated constant was under one at its end: every importer evaluates
        // the compiled constant (`mkLazyImportedParser`, `Lean/Parser/Extension.lean`, lines
        // 371 and 398), not the text the port read.
        let mut imported_hatches = Vec::new();
        let mut differs = None;
        for m in state.order.modules() {
            let Some(summary) = self.source.summary(&m.module) else {
                continue;
            };
            for h in summary.text_eval_hatches.iter().flatten() {
                if !imported_hatches.contains(h) {
                    imported_hatches.push(h.clone());
                }
            }
            if differs.is_none() {
                differs = summary.text_eval_differs.clone();
            }
        }
        if let Some(diff) = differs.filter(|_| !self.ignores_text_hatches()) {
            gaps.gap(StateGapCause::TextEvaluationDiffers { diff });
        }
        // A partial summary in the closure: the nearest such module in Lean's import order
        // (`importModulesCore` pushes a module after its imports, so the last one is the
        // nearest to the file).
        // An Assumed summary (step S4j): under [`Frontend::assume_user_code`] a user-code cause
        // of the importer; without it a partial summary like any other.
        let assumes = self.assumes_user_code();
        if !self.ignores_partial_imports() {
            if assumes {
                for m in state.order.modules() {
                    let Some(summary) = self.source.summary(&m.module) else {
                        continue;
                    };
                    if let SummaryStatus::Assumed { entry, .. } = &summary.status {
                        gaps.assumed(AssumedUserCode::ImportedAssumed {
                            module: m.module.clone(),
                            entry: entry.clone(),
                        });
                    }
                }
            }
            let partial = state.order.modules().iter().rev().find_map(|m| {
                let summary = self.source.summary(&m.module)?;
                match &summary.status {
                    SummaryStatus::Partial { cause, .. } => {
                        Some((m.module.clone(), StateGapCause::root_of(cause).to_owned()))
                    }
                    SummaryStatus::Assumed { entry, .. } if !assumes => Some((
                        m.module.clone(),
                        format!("UserCodeAssumed: {}", StateGapCause::root_of(entry)),
                    )),
                    _ => None,
                }
            });
            if let Some((module, cause)) = partial {
                gaps.gap(StateGapCause::ImportedSummaryPartial { module, cause });
            }
        }
        if let Some(m) = state
            .order
            .with_data()
            .find(|m| self.source.defines_duplicate(&m.module))
        {
            gaps.gap(StateGapCause::HeaderNotKnown(format!(
                "{} defines a parser constant or registration that another summary of the \
                     source defines too",
                m.module
            )));
        }
        if let Some(m) = state.data_not_shipped.first() {
            gaps.gap(StateGapCause::HeaderNotKnown(format!(
                "the data of {m} is not shipped ({} modules)",
                state.data_not_shipped.len()
            )));
        }
        let decls = state.env.decls.clone().unwrap_or_default();
        let scopes = ContextTracker::new(
            config.options.clone(),
            state.env.namespaces.clone(),
            Arc::new(LeanRegistration),
            decls,
        );
        #[cfg(feature = "instrument-faults")]
        let scopes = match self.fault {
            Some(FrontendFault::NoOwnVisibility) => {
                scopes.with_fault(crate::env::context::TrackerFault::OwnRegularPublic)
            }
            Some(FrontendFault::HandlerConstantsBehindCommand) => {
                scopes.with_fault(crate::env::context::TrackerFault::HandlerConstantsBehindCommand)
            }
            Some(FrontendFault::HandlerConstantsWithoutNamespaces) => scopes
                .with_fault(crate::env::context::TrackerFault::HandlerConstantsWithoutNamespaces),
            Some(FrontendFault::LaterHandlerBeforeEntering) => {
                scopes.with_fault(crate::env::context::TrackerFault::LaterHandlerBeforeEntering)
            }
            Some(FrontendFault::ExpanderBeforePendingScopes) => {
                scopes.with_fault(crate::env::context::TrackerFault::ExpanderBeforePendingScopes)
            }
            Some(FrontendFault::GuardFlagLastLeaf) => {
                scopes.with_fault(crate::env::context::TrackerFault::GuardFlagLastLeaf)
            }
            Some(FrontendFault::MutualDoubtNotAsked) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualDoubtNotAsked)
            }
            Some(FrontendFault::MutualDoubtEarlierOnly) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualDoubtEarlierOnly)
            }
            Some(FrontendFault::MutualDoubtByText) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualDoubtByText)
            }
            Some(FrontendFault::MutualRefusedElementSkippedOnly) => scopes
                .with_fault(crate::env::context::TrackerFault::MutualRefusedElementSkippedOnly),
            Some(FrontendFault::MutualHeaderMixNotAsked) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualHeaderMixNotAsked)
            }
            Some(FrontendFault::MutualNonrecNotAsked) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualNonrecNotAsked)
            }
            Some(FrontendFault::MutualDoubtConstantsOnly) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualDoubtConstantsOnly)
            }
            Some(FrontendFault::NoNamespacedExpansion) => {
                scopes.with_fault(crate::env::context::TrackerFault::NoNamespacedExpansion)
            }
            Some(FrontendFault::SkipDelimitsLocal) => {
                scopes.with_fault(crate::env::context::TrackerFault::SkipDelimitsLocal)
            }
            Some(FrontendFault::WrittenEndLocalScopeNotPlayed) => {
                scopes.with_fault(crate::env::context::TrackerFault::WrittenDelimitsSkipped)
            }
            Some(FrontendFault::MutualPreambleStepsNotAsked) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualPreambleStepsUnasked)
            }
            Some(FrontendFault::InnerMutualNotAsked) => {
                scopes.with_fault(crate::env::context::TrackerFault::InnerMutualUnasked)
            }
            Some(FrontendFault::MutualPreambleUnscoped) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualPreambleUnscoped)
            }
            Some(FrontendFault::WrittenAuxNamesDropped) => {
                scopes.with_fault(crate::env::context::TrackerFault::WrittenAuxDropped)
            }
            Some(FrontendFault::ParentlessConditionDropped) => {
                scopes.with_fault(crate::env::context::TrackerFault::ParentlessWithoutCondition)
            }
            Some(FrontendFault::ClosedListOnTouched) => {
                scopes.with_fault(crate::env::context::TrackerFault::ClosedListOnTouched)
            }
            Some(FrontendFault::RefusedDeclarationsEntered) => {
                scopes.with_fault(crate::env::context::TrackerFault::RefusedDeclarationsEntered)
            }
            Some(FrontendFault::DefinitionListEmpty) => {
                scopes.with_fault(crate::env::context::TrackerFault::DefinitionListEmpty)
            }
            Some(FrontendFault::InductiveListEmpty) => {
                scopes.with_fault(crate::env::context::TrackerFault::InductiveListEmpty)
            }
            Some(FrontendFault::TouchedCandidatesDropped) => {
                scopes.with_fault(crate::env::context::TrackerFault::TouchedCandidatesDropped)
            }
            Some(FrontendFault::InheritedSetDropped) => {
                scopes.with_fault(crate::env::context::TrackerFault::InheritedSetDropped)
            }
            Some(FrontendFault::TouchedStopsAtFirstHit) => {
                scopes.with_fault(crate::env::context::TrackerFault::TouchedStopsAtFirstHit)
            }
            Some(FrontendFault::ParentFirstHitTaken) => {
                scopes.with_fault(crate::env::context::TrackerFault::ParentFirstHitTaken)
            }
            Some(FrontendFault::TablesReadAsLeans) => {
                scopes.with_fault(crate::env::context::TrackerFault::TablesReadAsLeans)
            }
            Some(FrontendFault::SummaryConstantsCertain) => {
                scopes.with_fault(crate::env::context::TrackerFault::SummaryConstantsCertain)
            }
            Some(FrontendFault::ContestedNamesKept) => {
                scopes.with_fault(crate::env::context::TrackerFault::ContestedNamesKept)
            }
            Some(FrontendFault::CertainHitTrusted) => {
                scopes.with_fault(crate::env::context::TrackerFault::CertainHitTrusted)
            }
            Some(FrontendFault::ProtectedFlagTrusted) => {
                scopes.with_fault(crate::env::context::TrackerFault::ProtectedFlagTrusted)
            }
            Some(FrontendFault::DoubtfulLevelSkipped) => {
                scopes.with_fault(crate::env::context::TrackerFault::DoubtfulLevelSkipped)
            }
            Some(FrontendFault::MutualElementsNamespaced) => {
                scopes.with_fault(crate::env::context::TrackerFault::MutualElementsNamespaced)
            }
            Some(FrontendFault::ParentLocalsIgnored) => {
                scopes.with_fault(crate::env::context::TrackerFault::ParentLocalsIgnored)
            }
            Some(FrontendFault::DerivedStateKept) => {
                scopes.with_fault(crate::env::context::TrackerFault::DerivedStateKept)
            }
            Some(FrontendFault::RewrittenTextRead) => {
                scopes.with_fault(crate::env::context::TrackerFault::RewrittenTextRead)
            }
            Some(FrontendFault::VariableLetRecsDropped) => {
                scopes.with_fault(crate::env::context::TrackerFault::VariableLetRecsDropped)
            }
            Some(FrontendFault::DeclNameTermIgnored) => {
                scopes.with_fault(crate::env::context::TrackerFault::DeclNameTermIgnored)
            }
            Some(FrontendFault::StoredTacticsIgnored) => {
                scopes.with_fault(crate::env::context::TrackerFault::StoredTacticsIgnored)
            }
            Some(FrontendFault::LetRecIffFree) => {
                scopes.with_fault(crate::env::context::TrackerFault::LetRecIffFree)
            }
            Some(FrontendFault::SyntaxRootKept) => {
                scopes.with_fault(crate::env::context::TrackerFault::SyntaxRootKept)
            }
            Some(FrontendFault::BlockElementNamespaces) => {
                scopes.with_fault(crate::env::context::TrackerFault::BlockElementNamespaces)
            }
            Some(FrontendFault::RefusedBlockRuns) => {
                scopes.with_fault(crate::env::context::TrackerFault::RefusedBlockRuns)
            }
            Some(FrontendFault::ReservedBelowGeneratedFree) => {
                scopes.with_fault(crate::env::context::TrackerFault::ReservedBelowGeneratedFree)
            }
            Some(FrontendFault::RootAuxOnlyMatch) => {
                scopes.with_fault(crate::env::context::TrackerFault::RootAuxOnlyMatch)
            }
            Some(FrontendFault::RootAuxOneIndex) => {
                scopes.with_fault(crate::env::context::TrackerFault::RootAuxOneIndex)
            }
            Some(FrontendFault::RootAuxOff) => {
                scopes.with_fault(crate::env::context::TrackerFault::RootAuxOff)
            }
            Some(FrontendFault::ScopedNames(defect)) => {
                scopes.with_fault(crate::env::context::TrackerFault::Scoped(defect))
            }
            _ => scopes,
        };
        let parser_ext = crate::env::stack::ParserStateStack::new(
            state.env.state.clone(),
            state.env.scoped.clone(),
        );
        let consts = state.env.consts.clone();
        let export_view = ExportView::of_header(&state, &*self.source).map(Arc::new);
        // The initializer rule with the caller's `Elab.inServer` (the language server runs every
        // initializer, `Lean/Compiler/InitAttr.lean`, line 195).
        let aliases = if self.ignores_alias_rule() {
            Arc::new(super::alias::AliasesInForce::default())
        } else if config
            .options
            .get_bool(&super::alias::in_server_option(), false)
            && !state.aliases.is_empty()
        {
            let table = super::alias::AliasesInForce::of_order(&*self.source, &state.order, true);
            if let Some((alias, _)) = table.duplicates.first() {
                gaps.gap(StateGapCause::HeaderNotKnown(format!(
                    "alias `{alias}` has already been declared (Elab.inServer)"
                )));
            }
            Arc::new(table)
        } else {
            state.aliases.clone()
        };
        if let Some((module, alias)) = aliases.unknown.first() {
            gaps.gap(StateGapCause::HeaderNotKnown(format!(
                "whether the initializer of the alias `{alias}` of {module} is `meta` is not known"
            )));
        }
        if let Some(e) = aliases.failures.first() {
            gaps.gap(StateGapCause::HeaderNotKnown(format!(
                "alias not built: {e}"
            )));
        }
        let unknown = gaps.into_unknown(self.assumed_counted_known());
        let imported_rules = super::cmdkinds::ImportedRules::of_order(&*self.source, &state.order);
        #[cfg(feature = "instrument-faults")]
        let imported_rules = if self.fault == Some(FrontendFault::PrivateKindRulesForeign) {
            imported_rules.with_private_kinds_foreign()
        } else {
            imported_rules
        };
        let imported_rules = Arc::new(imported_rules);
        let narrowing_modules = Arc::new(super::classes::exported_closure(
            &state.imports,
            self.source.import_graph(),
        ));
        let after = FrontendState {
            parser_state: output.state,
            scopes,
            parser_ext,
            consts,
            own_consts: Arc::new(FileConsts::new()),
            parsers: Arc::new(self.file_parsers(aliases)),
            own_kinds: Arc::new(HashMap::new()),
            own_node_kinds: Arc::new(std::collections::HashSet::new()),
            imported_kinds: Arc::new(std::sync::OnceLock::new()),
            own_registrations: 0,
            handler_consts: Arc::new(std::collections::HashSet::new()),
            section_vars: SectionVars::new(),
            imported: Arc::new(state),
            next_index: 0,
            unknown,
            main_module: config.main_module.clone(),
            own_rules: Arc::new(OwnRules::default()),
            imported_rules,
            next_macro_scope: super::hygiene::FIRST_FRONTEND_MACRO_SCOPE + 1,
            used_quot_ctxts: Arc::new(std::collections::BTreeSet::new()),
            export_view,
            runtime_own: Arc::new(std::collections::HashSet::new()),
            not_parsers: Arc::new(std::collections::HashSet::new()),
            section_var_doubts: Arc::new(std::collections::HashSet::new()),
            own_user_types: Arc::new(std::collections::HashSet::new()),
            own_foreign_instance: None,
            class_attribute_by_hand: None,
            narrowing_modules,
            exports: Arc::new(super::export::ExportLog::default()),
            imported_hatches: Arc::new(imported_hatches),
            assumes_user_code: assumes,
        };
        HeaderStep {
            output,
            header_messages,
            after,
        }
    }

    /// What a text-evaluated constant of the file (`state`'s export log) or of an import (its
    /// summary's `text_eval_deps`) read, step S4h; `None` where the port has no record.
    fn text_deps_at(&self, state: &FrontendState, name: &Name) -> Option<Arc<[Name]>> {
        if let Some(d) = state.exports.text_deps(name) {
            return Some(d.clone());
        }
        let (module, _) = self.source.summary_const_mark(name)?;
        let summary = self.source.summary(module)?;
        let deps = summary.text_eval_deps.as_ref()?;
        let i = deps.binary_search_by(|d| d.constant.cmp(name)).ok()?;
        deps.get(i).map(|d| Arc::from(d.deps.clone()))
    }

    /// One command, parsed in the snapshot `before`, and its effect.
    ///
    /// ```
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::parser::InputContext;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let config = FileConfig::plain("A.lean");
    /// let input = InputContext::new("namespace A\n", "A.lean");
    /// let header = frontend.header(&input, &config);
    /// let step = frontend.command(&input, &header.after, &config);
    /// assert_eq!(frontend.context(&step.after).curr_namespace.to_string(), "A");
    /// ```
    pub fn command(
        &self,
        input: &InputContext,
        before: &FrontendState,
        config: &FileConfig,
    ) -> CommandStep {
        let failures = Arc::new(AtomicU64::new(0));
        let stack_evals = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut env = before
            .env(failures.clone())
            .with_stack_evals(stack_evals.clone());
        // Step S4t (`env::generated`): the conclusions from absence the parse itself takes (an
        // `open … in` resolving its namespaces).
        let parse_doubt = env.decls.as_mut().and_then(|d| {
            let g = d.generated.as_ref()?.with_fresh_record();
            d.generated = Some(g.clone());
            Some(g)
        });
        let context = before.scopes.module_context(Arc::new(env));
        let mut output =
            self.engine(config.max_depth)
                .parse_command(input, &context, &before.parser_state);
        if output.gap.is_none() {
            if let Some(hit) = parse_doubt.and_then(|d| {
                d.take_hits()
                    .into_iter()
                    .find(|h| !self.ignores_generated_doubt(h))
            }) {
                output.gap =
                    Some(crate::parser::EngineGap::GeneratedNameAtParse { name: hit.name });
            }
        }
        let open_in_failed = failures.load(std::sync::atomic::Ordering::Relaxed) > 0;
        // The condition `quot-parser-decl` of the door table (step S4k): a parser constant
        // outside the toolchain that `parserOfStackFn` evaluated while the command was parsed
        // is user code run at the parse, so the gap begins AT this command: its own tree is not
        // claimed (`CommandOutput::gap`, the driver's mechanism for a command whose parse left
        // Lean's behaviour), and every later command carries `UserCodeRunAt`.
        if output.gap.is_none() && !self.ignores_doors() && !self.ignores_quot_parser_decl() {
            // A log the port cannot read (poisoned) is not "no evaluation" (step S4l, entry 6;
            // finding B-F4): the parse may have evaluated anything, so the command is the door.
            let mut evals = stack_evals
                .lock()
                .map(|log| log.clone())
                .unwrap_or_else(|_| {
                    vec![crate::env::StackEval {
                        decl_name: Name::anonymous(),
                        module: None,
                        known: false,
                        is_descr: false,
                    }]
                });
            // A candidate of the file's own whose declared type is certainly no parser type
            // (step S4l, entry 2): not a door.
            evals.retain(|e| {
                e.known || e.module.is_some() || !before.not_parsers.contains(&e.decl_name)
            });
            #[cfg(feature = "instrument-faults")]
            if self.fault == Some(FrontendFault::UndecidedParserCandidatesIgnored) {
                evals.retain(|e| e.known);
            }
            let is_toolchain = |m: &Name| self.source.is_toolchain_module(m);
            let descr_deps = |n: &Name| self.text_deps_at(before, n);
            // A dependency of a description: a compiled parser outside the toolchain when the
            // constant table has it so; when the table lacks it (step S4l, entry 6, finding
            // B-F4), undecided (a door) when the file (unless its own reading classes it as
            // certainly no parser, entry 2) or a module outside the toolchain declares it, as
            // for the candidates of entry 2; a name only the toolchain declares is no parser
            // (the grammar data list every parser constant of the toolchain), and a name no
            // module declares is a category or an alias, which Lean evaluates no constant for.
            let decls = before.scopes.declarations();
            let compiled_user_parser = |n: &Name| match before.consts.get(n) {
                Some(c) => !c.is_descr && !c.module.as_ref().is_some_and(&is_toolchain),
                None => decls.declaring_modules(n).iter().any(|m| match m {
                    None => !before.not_parsers.contains(n),
                    Some(m) => !is_toolchain(m),
                }),
            };
            if let Some(decl) = super::usercode::quot_parser_decl_door(
                &evals,
                &is_toolchain,
                &descr_deps,
                &compiled_user_parser,
            ) {
                // A table without the condition row does not drop a found door (step S4l,
                // entry 6): the kind is then anonymous.
                let kind = super::usercode::quot_parser_decl_kinds()
                    .into_iter()
                    .next()
                    .unwrap_or_else(Name::anonymous);
                output.gap = Some(crate::parser::EngineGap::UserCodeAtParse { kind, decl });
            }
        }
        let (after, effect_messages) =
            self.effect_observed(input, before, &output, open_in_failed, true);
        let range = output
            .syntax
            .get_pos(false)
            .zip(output.syntax.get_tail_pos(false));
        CommandStep {
            output,
            range,
            effect_messages,
            after,
        }
    }

    /// The effect of a parsed command on the snapshot it was parsed in (`before`): the snapshot
    /// for the next command and the elaboration errors the effect predicts. `open_in_failed`:
    /// an `open … in` inside the command could not build a scoped parser while it was parsed.
    ///
    /// ```
    /// use oxilean_syntax::api::CommandParser;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::parser::InputContext;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let input = InputContext::new("section\n", "A.lean");
    /// let header = frontend.header(&input, &FileConfig::plain("A.lean"));
    /// let context = frontend.context(&header.after);
    /// let parsed = frontend.parse_command(&input, &context, &header.after.parser_state);
    /// let (after, messages) = frontend.effect(&input, &header.after, &parsed, false);
    /// assert!(messages.is_empty() && after.unknown.is_none());
    /// ```
    pub fn effect(
        &self,
        input: &InputContext,
        before: &FrontendState,
        output: &CommandOutput,
        open_in_failed: bool,
    ) -> (FrontendState, Vec<Message>) {
        self.effect_observed(input, before, output, open_in_failed, false)
    }

    /// [`Frontend::effect`]; `parse_observed`: the command was parsed by [`Frontend::command`],
    /// which tests the condition `quot-parser-decl` while it parses (step S4k). A tree parsed
    /// elsewhere is read conservatively: every dynamic quotation in it counts as C.
    fn effect_observed(
        &self,
        input: &InputContext,
        before: &FrontendState,
        output: &CommandOutput,
        open_in_failed: bool,
        parse_observed: bool,
    ) -> (FrontendState, Vec<Message>) {
        #[cfg(feature = "instrument-faults")]
        super::usercode::planted::set(faults::search_fault(self.fault));
        let mut after = before.clone();
        after.parser_state = output.state;
        // Step S4t (`env::generated`): the conclusions from absence of this command, recorded
        // by every copy of its declarations.
        let doubt = after.scopes.fresh_generated_record();
        let index = before.next_index;
        after.next_index = index + 1;
        // The user-code causes of the command passed over under the opt-in (step S4j).
        let mut assumed = Vec::new();
        let mut gap = match &output.gap {
            // User code Lean ran while it parsed the command (step S4k): RunAt, from this
            // command on (the command's own tree is not claimed: `output.gap`).
            Some(crate::parser::EngineGap::UserCodeAtParse { kind, .. }) => {
                if self.assumes_user_code() {
                    assumed.push(AssumedUserCode::RunAt(kind.clone()));
                    None
                } else {
                    Some(StateGapCause::UserCodeRunAt { kind: kind.clone() })
                }
            }
            other => other.clone().map(StateGapCause::Engine),
        }
        .or_else(|| open_in_failed.then_some(StateGapCause::OpenInParserNotBuilt));
        let mut effect_texts = Vec::new();
        if !is_terminal_command(&output.syntax) {
            let mut observer = Effects {
                frontend: self,
                top: &output.syntax,
                state: &mut after,
                step: u32::try_from(index).unwrap_or(u32::MAX),
                seq: 0,
                gap: None,
                assumed: Vec::new(),
                texts: Vec::new(),
                declared: Vec::new(),
                handed: 0,
                declares: (false, false),
                option_off_list: None,
                leaf_vars: None,
                expander: None,
            };
            // `withInitQuotContext` of `elabCommandTopLevel`: the command's own macro scope
            // context, its scopes starting again.
            let quot = super::hygiene::init_quot_context(
                &before.main_module,
                &output.syntax,
                input.input_string(),
                &before.used_quot_ctxts,
            );
            // `withInitQuotContext` starts the command's scopes at `firstFrontendMacroScope + 1`
            // and restores the counter when the command ends (`finally`); without source text
            // the command keeps the context and the counter it has.
            let restores = quot.is_some();
            let (quot_ctx, next_scope) = match quot {
                Some((ctx, used)) => {
                    observer.state.used_quot_ctxts = Arc::new(used);
                    (ctx, super::hygiene::FIRST_FRONTEND_MACRO_SCOPE + 1)
                }
                None => (before.main_module.clone(), before.next_macro_scope),
            };
            // The carried commands `elabCommandTopLevel` elaborates (`#guard_msgs in`): their
            // own contexts, which extend `usedQuotCtxts` for the commands after them.
            let mut carried_ctxs = Vec::new();
            {
                let mut used = (*observer.state.used_quot_ctxts).clone();
                expansions::top_level_contexts(
                    &before.main_module,
                    &output.syntax,
                    input.input_string(),
                    &mut used,
                    &mut carried_ctxs,
                );
                if !carried_ctxs.is_empty() {
                    observer.state.used_quot_ctxts = Arc::new(used);
                }
            }
            let expansions = Arc::new(Expansions {
                #[cfg(feature = "instrument-faults")]
                disabled: self.fault == Some(FrontendFault::NoMacroExpansion),
                moment: std::sync::Mutex::new((before.own_rules.clone(), before.own_kinds.clone())),
                start: before.own_rules.clone(),
                #[cfg(feature = "instrument-faults")]
                templates_disabled: self.fault == Some(FrontendFault::ImportedTemplatesNotRun),
                imported: (!self.ignores_imported_rules()).then(|| before.imported_rules.clone()),
                foreign_ignored: self.ignores_foreign_rules(),
                commands: AtomicU64::new(0),
                #[cfg(feature = "instrument-faults")]
                nested_unchecked: self.fault == Some(FrontendFault::NestedForeignUnchecked),
                #[cfg(feature = "instrument-faults")]
                synthesized_unasked: self.fault == Some(FrontendFault::SynthesizedStepNotAsked),
                #[cfg(feature = "instrument-faults")]
                start_template_kept: self.fault == Some(FrontendFault::ExpanderStartTemplateKept),
                rules_added: std::sync::atomic::AtomicBool::new(false),
                gap: std::sync::Mutex::new(None),
                quot_ctx: std::sync::Mutex::new(quot_ctx),
                carried_ctxs,
                top_levels: std::sync::Mutex::new(Vec::new()),
                is_module: before.scopes.declarations().is_module,
                #[cfg(feature = "instrument-faults")]
                carriers_disabled: self.fault == Some(FrontendFault::CarriersNotFollowed),
                next_scope: AtomicU64::new(next_scope),
                #[cfg(feature = "instrument-faults")]
                nested_off_by_one: self.fault == Some(FrontendFault::MacroScopeNestedOffByOne),
                depth: AtomicU64::new(0),
                #[cfg(feature = "instrument-faults")]
                imported_at_top_only: self.fault == Some(FrontendFault::ImportedRulesAtTopOnly),
                #[cfg(feature = "instrument-faults")]
                toolchain_macros_disabled: self.fault
                    == Some(FrontendFault::ToolchainMacrosNotExpanded),
            });
            // Rule R-3c (step S4w, part 3c): the expander reads the observer's rules and kinds
            // of the moment; the observer hands them over behind each of its operations.
            observer.expander = Some(expansions.clone());
            // A command the tracker takes apart itself (`namespace`, `open`, `… in`, …) whose
            // kind has a rule of the file: the tracker's effect is computed, but it is not known
            // to be Lean's (the leaves inside are checked one by one in `Effects::leaf`).
            let top_kind = output.syntax.get_kind();
            // The imports' rules for a toolchain kind the tracker takes apart (`elabCommand`
            // tries an import's macros and elaborators before the toolchain's).
            let active = |ns: &Name| {
                before
                    .parser_ext
                    .active_by_level()
                    .last()
                    .is_some_and(|a| a.contains(ns))
            };
            let imported_foreign = before
                .imported_rules
                .registered_by_import(&top_kind)
                .is_none()
                && before.imported_rules.may_have_rules(&top_kind, &active)
                && !self.ignores_imported_rules();
            // A kind the port follows by hand that another module registered (finding A-F5):
            // the tracker's or a wrapper's port does not apply; a leaf handler's is skipped in
            // `Effects::leaf`.
            let registry = &self.registry;
            let leaf_kind = registry.owner(&top_kind).is_some() && !registry.is_wrapper(&top_kind);
            if !leaf_kind && self.rebound(&top_kind, before) {
                observer.set_gap(StateGapCause::ElabCommandEffectUnknown(top_kind.clone()));
            }
            if !before.own_kinds.contains_key(&top_kind) && !self.ignores_foreign_rules() {
                // The file's own entries come first, then the imports' rules.
                if before.own_rules.may_have_rules(&top_kind) {
                    observer.set_gap(StateGapCause::ElabCommandEffectUnknown(top_kind));
                } else if imported_foreign {
                    let macro_first =
                        before.imported_rules.classify(&top_kind, &active) == ImportedClass::Macro;
                    observer.set_gap(if macro_first {
                        StateGapCause::MacroNotExpanded(top_kind)
                    } else {
                        StateGapCause::ElabCommandEffectUnknown(top_kind)
                    });
                }
            }
            // RunAt on the command's whole tree before any other cause of this command (step
            // S4i): a carrier or a kind the tracker takes apart reaches no leaf with its door.
            if !self.ignores_doors() {
                let unobserved_quot = (!parse_observed)
                    .then(|| super::usercode::quot_kind_in(&output.syntax))
                    .flatten();
                if let Some(kind) =
                    super::usercode::door_kind_in(&output.syntax).or(unobserved_quot)
                {
                    if self.assumes_user_code() {
                        observer.assumed.push(AssumedUserCode::RunAt(kind));
                    } else {
                        observer.gap = Some(StateGapCause::UserCodeRunAt { kind });
                    }
                }
            }
            let mut scopes = observer.state.scopes.clone();
            let effects =
                scopes.elaborate_expanding(&output.syntax, &mut observer, expansions.clone());
            let (mut observed_gap, texts) =
                (observer.gap.take(), std::mem::take(&mut observer.texts));
            assumed.extend(std::mem::take(&mut observer.assumed));
            if observed_gap.is_none() {
                observed_gap = expansions.gap.lock().ok().and_then(|mut g| g.take());
            }
            let declared = std::mem::take(&mut observer.declared);
            // The constants the handlers declared entered the tracker in the pass itself, each
            // right behind its leaf and before the next part of the command (step S4w, part
            // 3b: `ScopeObserver::handler_constants`; the elements of a `mutual` block behind
            // the block).
            let entered = scopes.handler_constant_entered();
            // The planted fault `GuardAsksLeafMoment`: the guard asks the observer's tracker (the
            // moment of the last leaf, whose flag is never set) in place of the pass's own.
            #[cfg(feature = "instrument-faults")]
            let entered = if self.fault == Some(FrontendFault::GuardAsksLeafMoment) {
                observer.state.scopes.handler_constant_entered()
            } else {
                entered
            };
            // The planted fault `GuardSilent`: the guard never speaks.
            #[cfg(feature = "instrument-faults")]
            let entered = entered && self.fault != Some(FrontendFault::GuardSilent);
            after.scopes = scopes;
            if !self.hides_handler_constants() {
                // The parts of one command: the handlers of a part read the tracker of its
                // moment (rule G2-1 of step S4w, part B), with the constants the earlier parts'
                // text names and their handlers declared. The name of a syntax command below
                // another part is still asked again over the constants after the command
                // (`pl_gen_macdefs`, `pl_gen_gensame`: landed, a cost at most), and a refusal
                // of the tracker in a command in which a constant entered that the text did
                // not name stays the landed guard's gap.
                let declaration = Name::dotted("Lean.Parser.Command.declaration");
                for made in declared
                    .iter()
                    .filter(|m| m.later_part && m.kind != declaration)
                {
                    for constant in &made.constants {
                        after
                            .scopes
                            .declarations()
                            .record_absent(constant, crate::env::generated::AbsentSite::DeclName);
                    }
                }
                if entered && !effects.issues.is_empty() && gap.is_none() {
                    gap = observed_gap
                        .take()
                        .or(Some(StateGapCause::ElabCommandEffectUnknown(
                            output.syntax.get_kind(),
                        )));
                }
            }
            if !restores {
                after.next_macro_scope = expansions.next_scope.load(Ordering::Relaxed);
            }
            effect_texts.extend(effects.issues.iter().map(ToString::to_string));
            effect_texts.extend(texts);
            if gap.is_none() {
                gap = observed_gap;
            }
            if gap.is_none() {
                gap = doubt
                    .as_ref()
                    .and_then(|d| self.generated_gap(d.take_hits()));
            }
            // The section variables were moved by the scope operations of the command (rule
            // G2-2: `Effects::push_scope`, `pop_scope`, the end of `leaf`). The planted fault
            // `SectionVarsOuterOnly` reads the outer command instead, after it, as before step
            // S4w (a carried `variable` in place).
            #[cfg(feature = "instrument-faults")]
            if self.fault == Some(FrontendFault::SectionVarsOuterOnly) {
                let mut applied = &output.syntax;
                while let Some((cmd, _)) = crate::frontend::decisions::carried(applied) {
                    applied = cmd;
                }
                if is_scope_kind(&applied.get_kind()) {
                    after.section_vars.apply(applied);
                }
            }
            if after.unknown.is_none() && gap.is_none() && !self.faulty() {
                debug_assert_eq!(
                    after.parser_ext.active_by_level(),
                    after.scopes.active_by_level(),
                    "the stack's active namespaces follow the tracker's, level by level"
                );
            }
        }
        if self.assumes_user_code() {
            super::state::fold_gap(
                &mut after.unknown,
                Some(index),
                gap,
                assumed,
                self.assumed_counted_known(),
            );
        } else if after.unknown.is_none() {
            after.unknown = gap.map(|cause| StateGap {
                command_index: Some(index),
                cause,
            });
        }
        let start = before.parser_state.pos;
        let effect_messages = effect_texts
            .into_iter()
            .map(|text| Message::error(input.file_name(), input.file_map(), start, None, text))
            .collect();
        (after, effect_messages)
    }

    /// Step S4t (`env::generated`): the gap of the first conclusion from absence on a name Lean
    /// may have generated (`None` when there is none).
    fn generated_gap(&self, hits: Vec<crate::env::generated::DoubtHit>) -> Option<StateGapCause> {
        let hit = hits
            .into_iter()
            .find(|h| !self.ignores_generated_doubt(h))?;
        Some(StateGapCause::ContextNotPlain {
            condition: super::plain::PlainCondition::GeneratedNameInDoubt {
                name: hit.name,
                namespace: hit.namespace,
                generator: hit.generator,
            },
            decision: "R3",
        })
    }

    /// The whole file: `crlf_to_lf` (`mkInputContext`), the header, then command after command
    /// until the terminal one (`Elab/Frontend.lean:79-82`); no command after a header whose
    /// imports failed (`Lean/Language/Lean.lean`, lines 508-509).
    ///
    /// ```
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let out = frontend.parse_file("def a := 1\r\ndef b := 2\r\n", &FileConfig::plain("A.lean"));
    /// assert_eq!(out.commands.len(), 3); // two definitions, the end of the input
    /// ```
    pub fn parse_file(&self, text: &str, config: &FileConfig) -> FileOutput {
        let text = crlf_to_lf(text);
        let input = InputContext::new(&text, &config.file_name);
        let header = self.header(&input, config);
        let mut commands: Vec<CommandStep> = Vec::new();
        // An import that fails is a header error, and Lean processes no command after a header
        // with errors (`Lean/Language/Lean.lean`, lines 508-509: `result? := none`).
        let header_failed = !header.header_messages.is_empty();
        if !header_failed {
            loop {
                let before = commands.last().map_or(&header.after, |c| &c.after);
                let step = self.command(&input, before, config);
                let terminal = is_terminal_command(&step.output.syntax);
                commands.push(step);
                if terminal {
                    break;
                }
            }
        }
        FileOutput {
            header,
            commands,
            text_len: text.len(),
        }
    }

    /// The parser context of a snapshot (for callers that parse by themselves).
    ///
    /// ```
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let out = frontend.parse_file("open Lean\n", &FileConfig::plain("A.lean"));
    /// let context = frontend.context(&out.header.after);
    /// assert!(context.curr_namespace.is_anonymous());
    /// ```
    pub fn context(&self, state: &FrontendState) -> ParserModuleContext {
        state.module_context()
    }
}

impl CommandParser for Frontend {
    /// `parseHeader` with the toolchain's header parser.
    fn parse_header(&self, input: &InputContext) -> CommandOutput {
        self.source.toolchain().frontend().parse_header(input)
    }

    /// `parseCommand` in `context`.
    fn parse_command(
        &self,
        input: &InputContext,
        context: &ParserModuleContext,
        state: &crate::api::ModuleParserState,
    ) -> CommandOutput {
        self.source
            .toolchain()
            .frontend()
            .parse_command(input, context, state)
    }
}

impl ModuleFrontend for Frontend {
    type Snapshot = FrontendState;

    fn context(&self, snapshot: &FrontendState) -> ParserModuleContext {
        snapshot.module_context()
    }

    /// The snapshot after the header for a plain file ([`FileConfig::plain`] with the input's
    /// file name); [`Frontend::header`] takes a configuration.
    fn after_header(&self, input: &InputContext, header: &CommandOutput) -> Effect<FrontendState> {
        let config = FileConfig::plain(input.file_name());
        let step = self.header_of(input, &config, header.clone());
        Effect {
            snapshot: step.after,
            messages: step.header_messages,
        }
    }

    fn after_command(
        &self,
        input: &InputContext,
        snapshot: &FrontendState,
        command: &CommandOutput,
    ) -> Effect<FrontendState> {
        let (snapshot, messages) = self.effect(input, snapshot, command, false);
        Effect { snapshot, messages }
    }
}
