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
//! 1. its kind is not one the file registered, so the parser that read it is one of the imports'
//!    (a toolchain command, global or scoped: its elaborators are the toolchain's, which the
//!    plan's sweep D4 measured: every toolchain command kind that changes the parser state has
//!    a handler): no parser effect, unless the file declared a macro or an elaborator for the
//!    kind (`macro_rules`, `elab_rules`, `@[command_elab k]`, `@[macro k]`, the names resolved
//!    as `syntaxNodeKindOfAttrParam` does), or one whose kind the port cannot name: then
//!    [`StateGapCause::ElabCommandEffectUnknown`] (`elabCommand` tries those first), also for a
//!    command a handler or the tracker would take;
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
//! The driver never stops early (decision O3): after a command whose effect is not known, every
//! later command is still parsed, and [`FrontendState::unknown`] carries the first cause to the
//! end of the file.

use super::cache::HeaderStateCache;
use super::exporting::{is_private_name, ExportView};
use super::header::{HeaderIssue, HeaderState};
use super::imports::HeaderSyntax;
use super::layered::ModuleSource;
use super::meta_marks;
use super::rules::{KindRule, OwnElaboration, OwnRules};
use super::state::{FileConfig, FileParsers, FrontendState, StateGap, StateGapCause};
use super::toolchain::Toolchain;
use super::FrontendError;
use crate::api::{
    is_terminal_command, CommandOutput, CommandParser, Effect, Message, ModuleFrontend,
};
use crate::command::cmd_macro::{no_elaborator_message, CommandMacro};
use crate::command::env::{entry_spec, insert_category, insert_registration, InFilePlace};
use crate::command::outcome::{CommandEffect, Outcome};
use crate::command::pdef::vars::{is_scope_kind, SectionVars};
use crate::command::pdef::FileConsts;
use crate::command::syntax_cmd::elaborated_exporting_in;
use crate::command::{ModuleContextEnv, Registry};
use crate::engine::EngineFrontend;
use crate::env::stack::BuildParser;
use crate::env::{
    CommandExpander, CommandScope, ContextTracker, Declarations, EntrySpec, EntryTier,
    LeanRegistration, Placed, ScopeObserver,
};
use crate::module::{crlf_to_lf, IrPhases};
use crate::name::Name;
use crate::parser::{InputContext, Parser, ParserConstError, ParserModuleContext};
use crate::syntax::{BytePos, Syntax};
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
    /// The commands, the terminal one last.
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

/// A planted defect of the driver (the feature `instrument-faults` only): the gates of mode N
/// must catch each.
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendFault {
    /// The driver applies no scoped activation to the state stack (`namespace`, `open`): scoped
    /// syntax is never in force.
    NoScopedActivation,
    /// The driver expands no command macro of the file (the macro step of `elabCommand` is
    /// skipped): the commands of a `macro` stay leaves, and the state after the first one is
    /// not known.
    NoMacroExpansion,
    /// The driver ignores the file's macros and elaborators for kinds it did not register
    /// (`macro_rules | `(#print $x) => …`, `@[command_elab check]`): such commands keep the
    /// toolchain's effect and the state stays known.
    NoForeignRules,
    /// Commands Lean elaborates with exporting on (`withExporting`: a non-local `syntax` of a
    /// `module` file and the commands that expand into one) read the private part of the
    /// environment, so parser constants and categories of modules imported without `public`
    /// stay visible.
    NoExporting,
    /// The context tracker counts the file's own declarations without a visibility modifier
    /// as public in a `module` file too (no private-by-default, `public section` not needed):
    /// a non-local `syntax` sees the file's private syntax abbreviations and parsers.
    NoOwnVisibility,
    /// The context tracker elaborates a namespaced declaration (`@[scoped term_parser] def
    /// Foo.p`) in the current scope instead of `namespace Foo … end Foo`
    /// (`expandNamespacedDeclaration`): its scoped attribute names the wrong namespace.
    NoNamespacedExpansion,
    /// The context tracker does not tell the driver's observer `set_delimits_local`
    /// (`end_local_scope`): a local entry of a namespaced declaration ends with `end Foo`.
    SkipDelimitsLocal,
    /// The `meta` check of a parser constant (`elabParserName?`, `getIRPhases`) is skipped: a
    /// `syntax` names the file's own non-`meta` parser of a `module` file.
    NoMetaCheck,
    /// Every imported toolchain parser is taken as not marked `meta` (`isMarkedMeta` false),
    /// so its module's `irPhases` decide alone.
    NoMetaMarks,
    /// The handler of declarations leaves a `ParserDescr` definition written as constructor
    /// applications unevaluated (the command fault `PdefDescrNotEvaluated`): a `syntax` naming
    /// it finds no parser.
    NoDescrEvaluation,
}

/// **The driver** (see the [module documentation](self)). Pure: the same arguments give the
/// same result.
pub struct Frontend {
    source: Arc<dyn ModuleSource>,
    header_cache: HeaderStateCache,
    registry: Registry,
    #[cfg(feature = "instrument-faults")]
    fault: Option<FrontendFault>,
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
            #[cfg(feature = "instrument-faults")]
            fault: None,
        }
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
        let state = HeaderState::build_cached(
            &*self.source,
            &syntax,
            config.main_module.clone(),
            &self.header_cache,
        );
        let start = output.syntax.get_pos(false).unwrap_or(BytePos::ZERO);
        let mut header_messages = Vec::new();
        let mut unknown = None;
        for issue in &state.issues {
            match issue {
                HeaderIssue::ParserNotBuilt(_) | HeaderIssue::Data(_) => {
                    unknown.get_or_insert(StateGap {
                        command_index: None,
                        cause: StateGapCause::HeaderNotKnown(issue.message()),
                    });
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
        if let Some(m) = state.data_not_shipped.first() {
            unknown.get_or_insert(StateGap {
                command_index: None,
                cause: StateGapCause::HeaderNotKnown(format!(
                    "the data of {m} is not shipped ({} modules)",
                    state.data_not_shipped.len()
                )),
            });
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
            Some(FrontendFault::NoNamespacedExpansion) => {
                scopes.with_fault(crate::env::context::TrackerFault::NoNamespacedExpansion)
            }
            Some(FrontendFault::SkipDelimitsLocal) => {
                scopes.with_fault(crate::env::context::TrackerFault::SkipDelimitsLocal)
            }
            _ => scopes,
        };
        let parser_ext = crate::env::stack::ParserStateStack::new(
            state.env.state.clone(),
            state.env.scoped.clone(),
        );
        let consts = state.env.consts.clone();
        let export_view = ExportView::of_header(&state, &*self.source).map(Arc::new);
        let after = FrontendState {
            parser_state: output.state,
            scopes,
            parser_ext,
            consts,
            own_consts: Arc::new(FileConsts::new()),
            parsers: Arc::new(FileParsers::new(self.source.clone())),
            own_kinds: Arc::new(HashMap::new()),
            own_registrations: 0,
            handler_consts: Arc::new(std::collections::HashSet::new()),
            section_vars: SectionVars::new(),
            imported: Arc::new(state),
            next_index: 0,
            unknown,
            main_module: config.main_module.clone(),
            own_rules: Arc::new(OwnRules::default()),
            next_macro_scope: FIRST_MACRO_SCOPE,
            export_view,
            runtime_own: Arc::new(std::collections::HashSet::new()),
        };
        HeaderStep {
            output,
            header_messages,
            after,
        }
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
        let context = before
            .scopes
            .module_context(Arc::new(before.env(failures.clone())));
        let output =
            self.engine(config.max_depth)
                .parse_command(input, &context, &before.parser_state);
        let open_in_failed = failures.load(std::sync::atomic::Ordering::Relaxed) > 0;
        let (after, effect_messages) = self.effect(input, before, &output, open_in_failed);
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
        let mut after = before.clone();
        after.parser_state = output.state;
        let index = before.next_index;
        after.next_index = index + 1;
        let mut gap = output
            .gap
            .clone()
            .map(StateGapCause::Engine)
            .or_else(|| open_in_failed.then_some(StateGapCause::OpenInParserNotBuilt));
        let mut effect_texts = Vec::new();
        if !is_terminal_command(&output.syntax) {
            let mut observer = Effects {
                frontend: self,
                state: &mut after,
                step: u32::try_from(index).unwrap_or(u32::MAX),
                seq: 0,
                gap: None,
                texts: Vec::new(),
            };
            let expansions = Arc::new(Expansions {
                #[cfg(feature = "instrument-faults")]
                disabled: self.fault == Some(FrontendFault::NoMacroExpansion),
                rules: before.own_rules.clone(),
                main_module: before.main_module.clone(),
                next_scope: AtomicU64::new(before.next_macro_scope),
            });
            // A command the tracker takes apart itself (`namespace`, `open`, `… in`, …) whose
            // kind has a rule of the file: the tracker's effect is computed, but it is not known
            // to be Lean's (the leaves inside are checked one by one in `Effects::leaf`).
            let top_kind = output.syntax.get_kind();
            if !before.own_kinds.contains_key(&top_kind)
                && before.own_rules.has_foreign_rules(&top_kind)
                && !self.ignores_foreign_rules()
            {
                observer.set_gap(StateGapCause::ElabCommandEffectUnknown(top_kind));
            }
            let mut scopes = observer.state.scopes.clone();
            let effects =
                scopes.elaborate_expanding(&output.syntax, &mut observer, expansions.clone());
            let (observed_gap, texts) = (observer.gap.take(), std::mem::take(&mut observer.texts));
            after.scopes = scopes;
            after.next_macro_scope = expansions.next_scope.load(Ordering::Relaxed);
            effect_texts.extend(effects.issues.iter().map(ToString::to_string));
            effect_texts.extend(texts);
            if gap.is_none() {
                gap = observed_gap;
            }
            // `variable`, `namespace`, `section`, `end` after the command (the section-variable
            // stack of the handlers reads the outer command, as the command pass does).
            if is_scope_kind(&output.syntax.get_kind()) {
                after.section_vars.apply(&output.syntax);
            }
            if after.unknown.is_none() && gap.is_none() && !self.faulty() {
                debug_assert_eq!(
                    after.parser_ext.active_by_level(),
                    after.scopes.active_by_level(),
                    "the stack's active namespaces follow the tracker's, level by level"
                );
            }
        }
        if after.unknown.is_none() {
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

    /// The whole file: `crlf_to_lf` (`mkInputContext`), the header, then command after command
    /// until the terminal one (`Elab/Frontend.lean:79-82`).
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
        loop {
            let before = commands.last().map_or(&header.after, |c| &c.after);
            let step = self.command(&input, before, config);
            let terminal = is_terminal_command(&step.output.syntax);
            commands.push(step);
            if terminal {
                break;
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

/// The first macro scope of a file's expansions (the driver's own counter).
const FIRST_MACRO_SCOPE: u64 = 1;

/// The macro step of `elabCommand` for the file's own command macros
/// ([`crate::command::cmd_macro`]): the commands of a kind whose only rule is the template of a
/// `macro` command are expanded, each expansion with a fresh macro scope.
struct Expansions {
    #[cfg(feature = "instrument-faults")]
    disabled: bool,
    rules: Arc<OwnRules>,
    main_module: Name,
    next_scope: AtomicU64,
}

impl CommandExpander for Expansions {
    fn expand(&self, stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
        #[cfg(feature = "instrument-faults")]
        if self.disabled {
            return None;
        }
        let OwnElaboration::Template(template) = self.rules.elaboration(&stx.get_kind()) else {
            return None;
        };
        let scope = self.next_scope.fetch_add(1, Ordering::Relaxed);
        template.expand(stx, &self.main_module, scope).ok()
    }
}

/// The kinds of command that define a command kind together with its macro (class 2 of the
/// no-handler rule): `macro`, `notation` and the mixfix commands. A kind registered by `syntax`
/// gets its meaning from a later `macro_rules` or `elab_rules`.
fn is_macro_definer(kind: &Name) -> bool {
    const MACRO_DEFINERS: [&str; 3] = [
        "Lean.Parser.Command.macro",
        "Lean.Parser.Command.notation",
        "Lean.Parser.Command.mixfix",
    ];
    MACRO_DEFINERS.iter().any(|k| *kind == Name::dotted(k))
}

/// The observer that applies a command's scope operations to the snapshot.
struct Effects<'a> {
    frontend: &'a Frontend,
    state: &'a mut FrontendState,
    step: u32,
    /// The number of the scope operation that adds entries, within the command (the tier's
    /// `activation` field: activations and registrations in the order they happen).
    seq: u32,
    gap: Option<StateGapCause>,
    texts: Vec<String>,
}

impl Effects<'_> {
    fn set_gap(&mut self, cause: StateGapCause) {
        self.gap.get_or_insert(cause);
    }

    fn file_module(&self) -> u32 {
        u32::try_from(self.state.imported.order.modules().len()).unwrap_or(u32::MAX)
    }

    /// The rule a command that registers `kind` declares with it: the template of a `macro`,
    /// the Lean code of `elab` / `binder_predicate`, the template of `notation` and mixfix
    /// commands (not instantiated for commands).
    fn note_definer_rules(&mut self, effect: &CommandEffect, definer: &Syntax) {
        let definer_kind = definer.get_kind();
        let rule = if let Some(m) = CommandMacro::of_macro(definer) {
            KindRule::Template(Arc::new(m))
        } else if is_macro_definer(&definer_kind)
            || definer_kind == *crate::command::macro_cmd::elab_kind()
            || definer_kind == *crate::command::macro_cmd::binder_predicate_kind()
        {
            KindRule::Opaque
        } else {
            return;
        };
        let mut rules = (*self.state.own_rules).clone();
        for reg in &effect.parsers {
            rules.note_rule(&reg.kind, rule.clone());
        }
        self.state.own_rules = Arc::new(rules);
    }

    /// The parser-typed constants a run-time declaration of a `module` file declared
    /// ([`FrontendState::runtime_own`]).
    fn note_runtime_constants(&mut self, effect: &CommandEffect) {
        use crate::command::outcome::ConstValue;
        let names: Vec<Name> = effect
            .constants
            .iter()
            .filter(|c| matches!(c.value, ConstValue::Parser(_) | ConstValue::Descr { .. }))
            .map(|c| c.name.clone())
            .collect();
        if names.is_empty() {
            return;
        }
        let mut set = (*self.state.runtime_own).clone();
        set.extend(names);
        self.state.runtime_own = Arc::new(set);
    }

    fn apply(&mut self, effect: &CommandEffect, kind: &Name) {
        self.texts.extend(effect.errors.iter().cloned());
        if !effect.constants.is_empty() {
            let mut names = (*self.state.handler_consts).clone();
            names.extend(effect.constants.iter().map(|c| c.name.clone()));
            self.state.handler_consts = Arc::new(names);
        }
        if effect.constants.is_empty() && effect.categories.is_empty() && effect.parsers.is_empty()
        {
            return;
        }
        let parsers = Arc::new(self.state.parsers.with_effect(effect));
        self.state.consts = self.state.consts_with(effect);
        if let Some(view) = &self.state.export_view {
            self.state.export_view = Some(Arc::new(view.with_effect(effect)));
        }
        let mut own_consts = (*self.state.own_consts).clone();
        own_consts.apply(effect);
        self.state.own_consts = Arc::new(own_consts);
        self.state.parsers = parsers.clone();
        for cat in &effect.categories {
            insert_category(&mut self.state.parser_ext, cat);
        }
        if effect.parsers.is_empty() {
            return;
        }
        self.seq += 1;
        let file_module = self.file_module();
        let build = |spec: &EntrySpec| -> Result<Parser, ParserConstError> {
            crate::env::ParserBuilder::entry_parser(&*parsers, spec)
        };
        let mut own_kinds = (*self.state.own_kinds).clone();
        for reg in &effect.parsers {
            let index = self.state.own_registrations;
            self.state.own_registrations = index.saturating_add(1);
            own_kinds.insert(reg.kind.clone(), kind.clone());
            let spec = entry_spec(reg, &self.state.main_module, Some(index));
            let place = InFilePlace {
                step: self.step,
                activation: self.seq,
                index,
                file_module,
            };
            if let Err(e) = insert_registration(&mut self.state.parser_ext, spec, place, &build) {
                self.set_gap(StateGapCause::RegistrationNotApplied(e.to_string()));
            }
        }
        self.state.own_kinds = Arc::new(own_kinds);
    }
}

impl ScopeObserver for Effects<'_> {
    fn push_scope(&mut self) {
        self.state.parser_ext.push_scope();
    }

    fn pop_scope(&mut self) {
        self.state.parser_ext.pop_scope();
    }

    fn activate(&mut self, ns: &Name) {
        #[cfg(feature = "instrument-faults")]
        if self.frontend.fault == Some(FrontendFault::NoScopedActivation) {
            return;
        }
        self.seq += 1;
        let step = self.step;
        let seq = self.seq;
        let parsers = self.state.parsers.clone();
        let build: &BuildParser<'_> =
            &|spec: &EntrySpec| crate::env::ParserBuilder::entry_parser(&*parsers, spec);
        let tier = |p: &Placed| EntryTier::InFile {
            step,
            activation: seq,
            module: p.module,
            index: p.index,
        };
        if let Err(e) = self.state.parser_ext.activate_scoped(ns, build, &tier) {
            match e {
                crate::env::stack::StackError::ParserNotBuilt { cat, decl, .. } => {
                    self.set_gap(StateGapCause::ScopedParserNotBuilt {
                        namespace: ns.clone(),
                        cat,
                        decl,
                    });
                }
                other => self.set_gap(StateGapCause::RegistrationNotApplied(other.to_string())),
            }
        }
    }

    fn set_delimits_local(&mut self, depth: usize) {
        self.state.parser_ext.set_delimits_local(depth);
    }

    fn leaf(&mut self, stx: &Syntax, scope: &CommandScope) {
        let registry = &self.frontend.registry;
        let kind = stx.get_kind();
        // The file's rules for a kind it did not register (the rules before this command:
        // a command's own rules apply to later commands): `elabCommand` tries the file's macros
        // and its newer elaborators before the toolchain's.
        let foreign = !self.state.own_kinds.contains_key(&kind)
            && self.state.own_rules.has_foreign_rules(&kind)
            && !self.frontend.ignores_foreign_rules();
        let mut rules = (*self.state.own_rules).clone();
        {
            let top = self.state.parser_ext.top();
            let own_kinds = &self.state.own_kinds;
            let is_kind = |n: &Name| top.has_kind(n) || own_kinds.contains_key(n);
            rules.note_command(stx, &scope.curr_namespace, &is_kind);
        }
        self.state.own_rules = Arc::new(rules);
        if foreign {
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind));
            return;
        }
        if registry.handles(stx) {
            // `withExporting`: only a `module` file has a public part to read from.
            let export_view = self.state.export_view.clone().filter(|_| {
                elaborated_exporting_in(registry.innermost(stx), scope.is_public)
                    && !self.frontend.ignores_exporting()
            });
            let mut env = self.state.env(Arc::new(AtomicU64::new(0)));
            if let Some(view) = &export_view {
                env = view.env(env);
            }
            let context = ParserModuleContext {
                env: Arc::new(env),
                options: scope.options.clone(),
                curr_namespace: scope.curr_namespace.clone(),
                open_decls: scope.open_decls.clone(),
            };
            let decls = self.state.scopes.declarations().clone();
            let handler_consts = self.state.handler_consts.clone();
            let contains = |n: &Name| decls.contains(n) || handler_consts.contains(n);
            let vars = self.state.section_vars.in_scope();
            let own_consts = self.state.own_consts.clone();
            let consts = move |n: &Name| {
                own_consts
                    .get(n)
                    .or_else(|| crate::command::pdef::core_const_info(n))
            };
            let public_decls = export_view.as_ref().map(|v| v.decls(&decls));
            let public_contains = |n: &Name| {
                !is_private_name(n)
                    && (public_decls.as_ref().is_some_and(|d| d.contains(n))
                        || handler_consts.contains(n))
            };
            let mut handler_env =
                ModuleContextEnv::new(&context, self.state.main_module.clone(), &contains)
                    .with_declarations(&decls)
                    .with_consts(&consts)
                    .with_section_variables(vars);
            if export_view.is_some() {
                handler_env = handler_env.with_exporting(&public_contains);
            }
            if decls.is_module && !self.frontend.ignores_own_visibility() {
                handler_env = handler_env.with_module_scope(scope.is_public);
            }
            // `getIRPhases` (`Lean/Compiler/MetaAttr.lean`, lines 79-96): an imported constant
            // (`getModuleIdxFor?` is `some`) is `.comptime` when marked `meta`, else the
            // `irPhases` of its module; one of the file's own is `.runtime` unless marked.
            let runtime_own = self.state.runtime_own.clone();
            let imported = self.state.imported.clone();
            let ignores_marks = self.frontend.ignores_meta_marks();
            let runtime_only = move |n: &Name| match meta_marks::toolchain_module_of(n) {
                Some(module) => {
                    let phases = if ignores_marks {
                        imported.order.get(module).map(|m| m.ir_phases)
                    } else {
                        meta_marks::toolchain_ir_phases(n, &imported.order)
                    };
                    phases == Some(IrPhases::Runtime)
                }
                None => runtime_own.contains(n),
            };
            if decls.is_module && !self.frontend.ignores_meta_check() {
                handler_env = handler_env.with_runtime_only(&runtime_only);
            }
            #[cfg(feature = "instrument-faults")]
            if self.frontend.fault == Some(FrontendFault::NoDescrEvaluation) {
                handler_env = handler_env
                    .with_fault(Some(crate::command::CommandFault::PdefDescrNotEvaluated));
            }
            match registry.handle(&handler_env, stx) {
                Some(Outcome::Registered(e)) | Some(Outcome::NoParserEffect(e)) => {
                    let innermost = registry.innermost(stx);
                    if decls.is_module && !scope.is_meta && is_runtime_declaration(innermost) {
                        self.note_runtime_constants(&e);
                    }
                    self.apply(&e, &innermost.get_kind());
                    self.note_definer_rules(&e, innermost);
                }
                Some(Outcome::ElabError(m)) => self.texts.push(m),
                Some(Outcome::NotImplemented(r)) => {
                    self.set_gap(StateGapCause::CommandNotImplemented(r))
                }
                None => self.set_gap(StateGapCause::CommandNotImplemented(
                    crate::command::outcome::NotImplemented(format!("no handler for {kind}")),
                )),
            }
            return;
        }
        // The command was parsed by a parser in force: one of the file's own registrations, or
        // one of the imports (the toolchain's, global or scoped).
        let Some(definer) = self.state.own_kinds.get(&kind).cloned() else {
            // Class 1: a toolchain command without a parser effect.
            return;
        };
        let not_expanded = match self.state.own_rules.elaboration(&kind) {
            // `elabCommand`'s last case: Lean's error, nothing else happens.
            OwnElaboration::NoElaborator => {
                self.texts.push(no_elaborator_message(&kind));
                return;
            }
            // A template the tracker did not expand (it cannot be instantiated, or the macro
            // was defined in this very command).
            OwnElaboration::Template(_) => true,
            OwnElaboration::Unknown { macro_like } => macro_like || is_macro_definer(&definer),
        };
        if not_expanded {
            self.set_gap(StateGapCause::MacroNotExpanded(kind));
        } else {
            self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind));
        }
    }
}

/// A declaration (`Lean.Parser.Command.declaration`) whose modifiers do not mark it `meta`
/// (`declModifiers`' fifth argument, `computeKind`: `meta` or `noncomputable`): what it
/// declares is for run time only in a `module` file (`getIRPhases`, `isMarkedMeta`). The `meta
/// def` a syntax-defining command generates is marked (`Lean/Elab/Syntax.lean`, line 493).
fn is_runtime_declaration(stx: &Syntax) -> bool {
    if stx.get_kind().to_string() != "Lean.Parser.Command.declaration" {
        return false;
    }
    !stx.get_arg(0)
        .get_arg(4)
        .get_args()
        .iter()
        .any(|k| k.get_kind().to_string() == "Lean.Parser.Command.meta")
}
