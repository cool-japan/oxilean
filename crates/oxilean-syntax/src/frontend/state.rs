//! **The snapshot of mode N** ([`FrontendState`]): everything the parser of the next command
//! depends on, as Lean keeps it between two commands (`ModuleParserState` and the parts of
//! `Command.State` the parser reads; `Lean/Language/Lean.lean:593-601`), and the parsers of the
//! file's own registrations ([`FileParsers`]).
//!
//! A snapshot is a value: cloning it costs reference counts, and parsing the next command from a
//! kept snapshot gives the same result as parsing it in the run that made the snapshot (an
//! editor resumes from the snapshot of the command before an edit).

use super::alias::AliasesInForce;
use super::header::HeaderState;
use super::imported::ImportedCompile;
use super::layered::ModuleSource;
use crate::api::ModuleParserState;
use crate::command::outcome::{CommandEffect, ConstValue, NotImplemented};
use crate::command::pdef::vars::SectionVars;
use crate::command::pdef::FileConsts;
use crate::engine::toolchain::ToolchainApp;
use crate::engine::EngineAlgebra;
use crate::env::stack::ParserStateStack;
use crate::env::{ConstTable, ContextTracker, EntrySpec, ParserBuilder, ParserConstInfo, StateEnv};
use crate::grammar::{
    AliasDef, Compiler, ConstDef, ConstSource, DescrTree, Grammar, GrammarCompiler, MappingRecord,
};
use crate::name::Name;
use crate::parser::{
    AliasEntry, EngineGap, Options, Parser, ParserConst, ParserConstError, ParserFn,
    ParserModuleContext, DEFAULT_MAX_DEPTH,
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

/// What the caller says about the file (Lean: the module name Lake gives, and the lakefile's
/// `leanOptions`).
#[derive(Clone, Debug)]
pub struct FileConfig {
    /// The name messages carry.
    pub file_name: String,
    /// `env.mainModule` (private names).
    pub main_module: Name,
    /// The options set before the header (a package's `leanOptions`); [`Options::new`] for a
    /// plain file.
    pub options: Options,
    /// The engine's depth limit ([`DEFAULT_MAX_DEPTH`] unless the caller runs the parser on a
    /// thread with a large stack).
    pub max_depth: usize,
}

impl FileConfig {
    /// A plain file: no option, the default depth limit, the main module `[anonymous]` (Lean's
    /// `lean <file>` without a module name).
    pub fn plain(file_name: &str) -> FileConfig {
        FileConfig {
            file_name: file_name.to_owned(),
            main_module: Name::anonymous(),
            options: Options::new(),
            max_depth: DEFAULT_MAX_DEPTH,
        }
    }
}

/// Why the state after a command is not known to be Lean's.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StateGapCause {
    /// The command's tree ends at an engine gap: its effect is computed from a tree that is not
    /// Lean's.
    Engine(EngineGap),
    /// A command handler answered "not implemented" for the command (or a command inside it).
    CommandNotImplemented(NotImplemented),
    /// A scoped entry that an activation of the driver puts in force has no parser.
    ScopedParserNotBuilt {
        /// The namespace activated.
        namespace: Name,
        /// The category of the entry.
        cat: Name,
        /// Its declaration.
        decl: Name,
    },
    /// An activation of an `open … in` inside the command could not build a scoped parser: the
    /// engine parsed the command without that activation (the engine's counter,
    /// [`StateEnv::with_activation_failures`], names no entry).
    OpenInParserNotBuilt,
    /// A registration of the file whose parser cannot be built or that the state refuses.
    RegistrationNotApplied(String),
    /// A command defined in the file by a macro (`macro`, `notation`, `syntax` with
    /// `macro_rules`): its expansion is not run (task 5.1, step S2b).
    MacroNotExpanded(Name),
    /// A command elaborated by Lean code outside the toolchain whose effect no measured list
    /// gives (a command the file declares with `elab` or a `syntax` of its own).
    ElabCommandEffectUnknown(Name),
    /// A `local` macro or elaborator rule was added behind `end_local_scope` (the middle of
    /// `C₁ in C₂`, a namespaced declaration) at a scope level in which a namespace was
    /// activated afterwards: Lean sets the level's `delimitsLocal` again exactly when the
    /// extension has scoped entries for that namespace
    /// (`Lean/ScopedEnvExtension.lean`, lines 312-317), which the port cannot say, so the
    /// levels the rule reaches are not known (step S4w, package 9, rule R-9c). The words name
    /// the rule.
    RulesScopeInDoubt(String),
    /// A command registers a kind or declares a name with a macro scope the port does not
    /// know (step S4d, entry 1): the expansion that made it ran after an elaborator whose
    /// macro scopes the port does not count, in the same top-level command (Lean's
    /// `nextMacroScope` is then the elaborator's code's), so the hygienic name is not known.
    MacroScopeUnknown(Name),
    /// A module of the file's import closure has a partial summary (its own run reached a
    /// command whose effect is not known, [`super::summary::SummaryStatus::Partial`]): what it
    /// gives the file is not known to be complete, so the state after the header is not known
    /// to be Lean's. The module is the nearest one in Lean's import order (the last of the
    /// closure's modules, which `importModules` lists after their own imports); `cause` is the
    /// root cause that summary records (its own cause, or, when that module's run itself
    /// started with this gap, the root it carries: [`StateGapCause::root_of`]).
    ImportedSummaryPartial {
        /// The module.
        module: Name,
        /// The root cause its summary records.
        cause: String,
    },
    /// The header loads data the crate does not ship, or a parser of an import does not build
    /// ([`HeaderState::data_not_shipped`], [`super::header::HeaderIssue::ParserNotBuilt`]).
    HeaderNotKnown(String),
    /// **Code written outside the toolchain is in force** (step S4h; the user-code decision of
    /// wave W11, rule E): an entry of an imported module's summary
    /// ([`super::summary::SummaryUserCode`]) that Lean runs in this file, the first in Lean's
    /// import order: an initializer the port does not follow (it runs at the import) or a
    /// function an initializer's registration stores (Lean runs it later: at the import, at
    /// `open`, where an attribute is applied or erased, ...). What that code does to the parser
    /// state is not known from the text.
    UserCodeInForce {
        /// The entry.
        entry: super::summary::UserCodeEntry,
    },
    /// **A value the port computes from text is not the one Lean's compiled code gives** (step
    /// S4h, S-U0 of the W11 user-code decision, finding A11): the command evaluated a
    /// constant from its text (or used such a value) that is, or read, a constant under a
    /// hatch in force ([`super::summary::TextEvalHatch`]: `implemented_by`, `extern`, a
    /// `csimp` lemma), here or in an import; or, for the header, an imported module's
    /// text-evaluated constant was under one at the end of that module
    /// ([`super::summary::ModuleSummary::text_eval_differs`]).
    TextEvaluationDiffers {
        /// The first such case.
        diff: super::summary::TextEvalDiff,
    },
    /// **A door: Lean runs code outside the toolchain at this command** (step S4i, RunAt of
    /// rule E, the W11 user-code decision D3.2): a node of the command's tree, of an expansion
    /// the driver follows, or a tactic kind of a `by` default of the import closure
    /// ([`super::summary::ModuleSummary::auto_tactic_kinds`]) has a `kind … C` row of the door
    /// table (`data/doors.tsv`: `#eval`, `run_cmd`, `native_decide`, `decide +native`, …).
    /// Once set it stays for every later command; no measured answer of
    /// [`super::Frontend::with_measured_no_effect`] lifts it.
    UserCodeRunAt {
        /// The door kind.
        kind: Name,
    },
    /// **A summary of the import closure does not record rule E's facts** (step S4i, the W11
    /// user-code decision D3.2: "if the driver cannot tell, it is a registration"): a module
    /// outside the toolchain whose summary has no `user_code` or no `auto_tactic_kinds`
    /// (`None`: a summary made by another producer, or a caller's hand-made one) may hold user
    /// code in force or a door the port cannot see; every command of the importer is behind
    /// it. The toolchain's own summaries are exempt: the door table speaks for the toolchain.
    UserCodeNotRecorded {
        /// The first such module of the closure, in import order.
        module: Name,
    },
    /// **The elaboration context is not shown to be plain** (step S4n,
    /// [`super::plain::plain_elaboration`]): a decision of the port that depends on what Lean's
    /// elaboration does (a parser constant, what a syntax-defining command registers, a
    /// template) is undecided, for the condition named. Never passed over under the opt-in
    /// Assumed: it is no user code the port assumes inert, it is Lean's elaboration the port
    /// cannot show.
    ContextNotPlain {
        /// The first condition the port cannot show.
        condition: super::plain::PlainCondition,
        /// The decision it made undecided (`E1` definition, `E2` generating command, `E3`
        /// template, `entry 1` a parser name).
        decision: &'static str,
    },
    /// **Assumed: user code is in force or ran, and the caller chose to trust that it left the
    /// parser state alone** (step S4j, S-U4 of the W11 user-code decision, D3.5; only under
    /// [`super::Frontend::assume_user_code`]). Every gap before this state was a user-code cause
    /// ([`StateGapCause::UserCodeInForce`], [`StateGapCause::UserCodeRunAt`], or an import whose
    /// summary is [`super::summary::SummaryStatus::Assumed`]); the driver computed on as if that
    /// code had changed nothing the parser reads. The library has **not** shown that it did:
    /// the state is Lean's only if the assumption holds. Any other gap replaces this cause (the
    /// first real gap wins). It is never `None`, so a caller that reads `unknown.is_none()` as
    /// known never reads it as known.
    UserCodeAssumed {
        /// The first user-code cause the driver passed over.
        first: AssumedUserCode,
        /// How many user-code causes it passed over up to this state, each distinct cause once
        /// per step: at the header every entry in force, every import read as Assumed and the
        /// closure's `by`-default door; at each command every registration it makes and each
        /// door kind it runs.
        count: u32,
    },
}

/// A user-code cause the driver passed over under [`super::Frontend::assume_user_code`] (the
/// first one is named by [`StateGapCause::UserCodeAssumed`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AssumedUserCode {
    /// A registration of user code in force ([`StateGapCause::UserCodeInForce`]).
    InForce(super::summary::UserCodeEntry),
    /// A door kind ([`StateGapCause::UserCodeRunAt`]).
    RunAt(Name),
    /// A macro or elaborator rule from outside the toolchain that may be in force for a
    /// toolchain kind (step S4n, entry 3: [`StateGapCause::ContextNotPlain`] with
    /// [`super::plain::PlainCondition::ForeignRule`]); the decisions were taken as if it were
    /// not.
    ForeignRule(String),
    /// An instance from outside the toolchain whose conclusion is not shown harmless (step
    /// S4n, entry 4: [`super::plain::PlainCondition::ForeignInstance`]); the decisions were
    /// taken as if it were not in force.
    ForeignInstance(String),
    /// An import whose summary was computed under the opt-in and is
    /// [`super::summary::SummaryStatus::Assumed`]: the module's own run passed over user code.
    ImportedAssumed {
        /// The module.
        module: Name,
        /// The first entry its summary names.
        entry: String,
    },
}

impl AssumedUserCode {
    /// The user-code cause a gap cause is, if any (what [`super::Frontend::assume_user_code`]
    /// passes over): [`StateGapCause::UserCodeInForce`] and [`StateGapCause::UserCodeRunAt`].
    pub(crate) fn of_cause(cause: &StateGapCause) -> Option<AssumedUserCode> {
        match cause {
            StateGapCause::UserCodeInForce { entry } => {
                Some(AssumedUserCode::InForce(entry.clone()))
            }
            StateGapCause::UserCodeRunAt { kind } => Some(AssumedUserCode::RunAt(kind.clone())),
            StateGapCause::ContextNotPlain {
                condition: super::plain::PlainCondition::ForeignRule { rule },
                ..
            } => Some(AssumedUserCode::ForeignRule(rule.clone())),
            StateGapCause::ContextNotPlain {
                condition: super::plain::PlainCondition::ForeignInstance { instance },
                ..
            } => Some(AssumedUserCode::ForeignInstance(instance.clone())),
            _ => None,
        }
    }

    /// The text a summary records for it ([`super::summary::SummaryStatus::Assumed`]).
    pub fn summary_text(&self) -> String {
        match self {
            AssumedUserCode::ImportedAssumed { entry, .. } => entry.clone(),
            other => format!("{other:?}"),
        }
    }
}

/// **The status of a state** ([`FrontendState::status`]): known, assumed under the caller's
/// opt-in, or a named gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandStatus<'a> {
    /// Lean ran no code from outside the toolchain up to here and no other gap applies: the
    /// state is Lean's (rule E, the W11 user-code decision, section 0).
    Known,
    /// Only user code stands between the state and known, and the caller assumed it inert
    /// ([`super::Frontend::assume_user_code`]): the gap holds
    /// [`StateGapCause::UserCodeAssumed`].
    Assumed(&'a StateGap),
    /// A named gap.
    Gap(&'a StateGap),
}

/// One cause the header met, in the order the driver checks them.
enum HeaderCause {
    Gap(StateGapCause),
    Assumed(AssumedUserCode),
}

/// The causes of the header's gap (step S4j): without the opt-in the first one names the gap;
/// with [`super::Frontend::assume_user_code`] the first cause that is not user code does, and
/// when there is none, the user-code causes make [`StateGapCause::UserCodeAssumed`].
pub(crate) struct HeaderGaps {
    assume: bool,
    causes: Vec<HeaderCause>,
}

impl HeaderGaps {
    pub(crate) fn new(assume: bool) -> HeaderGaps {
        HeaderGaps {
            assume,
            causes: Vec::new(),
        }
    }

    /// A cause; a user-code one is passed over under the opt-in.
    pub(crate) fn gap(&mut self, cause: StateGapCause) {
        match AssumedUserCode::of_cause(&cause).filter(|_| self.assume) {
            Some(code) => self.causes.push(HeaderCause::Assumed(code)),
            None => self.causes.push(HeaderCause::Gap(cause)),
        }
    }

    /// A user-code cause that only exists under the opt-in (an Assumed import).
    pub(crate) fn assumed(&mut self, code: AssumedUserCode) {
        self.causes.push(HeaderCause::Assumed(code));
    }

    /// The header's gap.
    pub(crate) fn into_unknown(self, assumed_as_known: bool) -> Option<StateGap> {
        let mut real = None;
        let mut assumed = Vec::new();
        for c in self.causes {
            match c {
                HeaderCause::Gap(cause) => {
                    real.get_or_insert(cause);
                }
                HeaderCause::Assumed(code) => assumed.push(code),
            }
        }
        let mut unknown = None;
        fold_gap(&mut unknown, None, real, assumed, assumed_as_known);
        unknown
    }
}

/// Folds what one step found into the carried gap (step S4j, D3.5): a real gap already
/// carried stays; a real cause of the step replaces an assumed one (the first real gap wins);
/// otherwise the step's user-code causes start or extend [`StateGapCause::UserCodeAssumed`].
/// `assumed_as_known` is the planted fault `AssumedCountedKnown` (the assumed cause leaves the
/// state `None`).
pub(crate) fn fold_gap(
    carried: &mut Option<StateGap>,
    command_index: Option<usize>,
    real: Option<StateGapCause>,
    assumed: Vec<AssumedUserCode>,
    assumed_as_known: bool,
) {
    let carried_assumed = match carried {
        None => false,
        Some(g) => {
            if !matches!(g.cause, StateGapCause::UserCodeAssumed { .. }) {
                return;
            }
            true
        }
    };
    if let Some(cause) = real {
        *carried = Some(StateGap {
            command_index,
            cause,
        });
        return;
    }
    if assumed_as_known {
        return;
    }
    // One cause once per step (a door met by the tree test and by its handler is one run).
    let mut distinct: Vec<AssumedUserCode> = Vec::with_capacity(assumed.len());
    for a in assumed {
        if !distinct.contains(&a) {
            distinct.push(a);
        }
    }
    let assumed = distinct;
    let n = u32::try_from(assumed.len()).unwrap_or(u32::MAX);
    if carried_assumed {
        if let Some(StateGap {
            cause: StateGapCause::UserCodeAssumed { count, .. },
            ..
        }) = carried
        {
            *count = count.saturating_add(n);
        }
    } else if let Some(first) = assumed.into_iter().next() {
        *carried = Some(StateGap {
            command_index,
            cause: StateGapCause::UserCodeAssumed { first, count: n },
        });
    }
}

/// The prefix of a summary's cause text when the module's own run started with
/// [`StateGapCause::ImportedSummaryPartial`]: `ImportedSummaryPartial(<module>): <root cause>`.
const IMPORTED_PARTIAL_PREFIX: &str = "ImportedSummaryPartial(";

impl StateGapCause {
    /// The text a summary records for this cause ([`super::summary::SummaryStatus::Partial`]).
    /// For [`StateGapCause::ImportedSummaryPartial`] it is flat,
    /// `ImportedSummaryPartial(<module>): <root cause>`, so that a chain of partial summaries
    /// does not nest its causes (the root is the cause of the module whose own run reached the
    /// gap); for any other cause its `Debug` form.
    ///
    /// ```
    /// use oxilean_syntax::frontend::StateGapCause;
    /// use oxilean_syntax::name::Name;
    /// let root = StateGapCause::MacroNotExpanded(Name::mk_simple("m"));
    /// let first = StateGapCause::ImportedSummaryPartial {
    ///     module: Name::mk_simple("A"),
    ///     cause: StateGapCause::root_of(&root.summary_text()).to_owned(),
    /// };
    /// let second = StateGapCause::ImportedSummaryPartial {
    ///     module: Name::mk_simple("B"),
    ///     cause: StateGapCause::root_of(&first.summary_text()).to_owned(),
    /// };
    /// assert_eq!(second.summary_text(), format!("ImportedSummaryPartial(B): {root:?}"));
    /// ```
    pub fn summary_text(&self) -> String {
        match self {
            StateGapCause::ImportedSummaryPartial { module, cause } => {
                format!("{IMPORTED_PARTIAL_PREFIX}{module}): {cause}")
            }
            other => format!("{other:?}"),
        }
    }

    /// The root cause in a summary's cause text: the text after the
    /// `ImportedSummaryPartial(<module>): ` prefix of [`StateGapCause::summary_text`], or the
    /// whole text.
    pub fn root_of(text: &str) -> &str {
        match text.strip_prefix(IMPORTED_PARTIAL_PREFIX) {
            Some(rest) => rest.split_once("): ").map_or(text, |(_, root)| root),
            None => text,
        }
    }
}

/// The first command whose effect is not known, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateGap {
    /// Its index (0-based, the header excluded); `None` for the header.
    pub command_index: Option<usize>,
    /// Why.
    pub cause: StateGapCause,
}

/// **The constants of the file**, as the description compiler reads them: the toolchain's
/// grammar with the file's own parser descriptions, parser-typed definitions and categories on
/// top (the constants a command declares are those of its handler's outcome).
#[derive(Clone)]
pub struct FileSource {
    grammar: Arc<Grammar>,
    own: Arc<HashMap<Name, ConstDef>>,
    own_leading: Arc<HashMap<Name, bool>>,
    own_categories: Arc<HashSet<Name>>,
    /// The character mappings the file's definitions built (`def m := mkMapping "…" "…"`).
    own_mappings: Arc<HashMap<Name, Arc<MappingRecord>>>,
    aliases: Arc<AliasesInForce>,
}

impl FileSource {
    /// The source of a file that declared nothing, with the alias table `aliases` (the
    /// compiler of imported parsers, module `frontend::imported`).
    pub(crate) fn imported_only(grammar: Arc<Grammar>, aliases: Arc<AliasesInForce>) -> FileSource {
        FileSource {
            grammar,
            own: Arc::new(HashMap::new()),
            own_leading: Arc::new(HashMap::new()),
            own_categories: Arc::new(HashSet::new()),
            own_mappings: Arc::new(HashMap::new()),
            aliases,
        }
    }
}

impl ConstSource for FileSource {
    fn const_def(&self, name: &Name) -> Option<ConstDef> {
        match self.own.get(name) {
            Some(def) => Some(def.clone()),
            None => self.grammar.const_def(name),
        }
    }

    fn alias(&self, alias: &Name) -> Option<AliasDef> {
        // A file's own `register_parser_alias` is in force only in its importers; an alias of
        // a summary only when its initializer ran (`super::alias`).
        self.aliases.def(alias, &*self.grammar)
    }

    fn is_category(&self, cat: &Name) -> bool {
        self.own_categories.contains(cat) || self.grammar.is_category(cat)
    }

    fn mapping(&self, name: &Name) -> Option<Arc<MappingRecord>> {
        if let Some(m) = self.own_mappings.get(name) {
            return Some(m.clone());
        }
        self.grammar.mapping(name)
    }

    fn leading(&self, name: &Name) -> Option<bool> {
        if let Some(ConstDef::Descr { trailing, .. }) = self.own.get(name) {
            return Some(!trailing);
        }
        if let Some(l) = self.own_leading.get(name) {
            return Some(*l);
        }
        self.grammar.leading(name)
    }
}

/// The compiler of the file's descriptions.
pub type FileCompiler = Compiler<EngineAlgebra, FileSource>;

/// **The parser builder of a file**: the module source's parsers for imported registrations, the
/// file's compiler ([`FileSource`]) for the file's own registrations and constants. A new one
/// is made when a command declares constants, registrations or categories (the old one stays
/// with the snapshots before it).
pub struct FileParsers {
    modules: Arc<dyn ModuleSource>,
    source: FileSource,
    compiler: FileCompiler,
    own_entries: Arc<HashMap<(Name, Name), Arc<DescrTree>>>,
    cache: Mutex<HashMap<(Name, Name), Result<Parser, ParserConstError>>>,
    /// The compiler of imported parsers that reach an alias of the source which differs in the
    /// file (`mkLazyImportedParser` with the file's alias table, module `frontend::imported`); `None`
    /// when no alias differs.
    imported: Option<Arc<ImportedCompile>>,
}

impl std::fmt::Debug for FileParsers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileParsers")
            .field("own_consts", &self.source.own.len())
            .field("own_entries", &self.own_entries.len())
            .finish_non_exhaustive()
    }
}

impl FileParsers {
    /// The builder of a file of the toolchain's imports that has declared nothing yet (the form
    /// of 0.1.7; [`FileParsers::of_source`] takes any module source).
    pub fn new(toolchain: Arc<super::toolchain::Toolchain>) -> FileParsers {
        FileParsers::of_source(toolchain)
    }

    /// The builder of a file that has declared nothing yet, with every alias of the summaries
    /// of `modules` in force.
    pub fn of_source(modules: Arc<dyn ModuleSource>) -> FileParsers {
        FileParsers::with_aliases(modules, Arc::new(AliasesInForce::default()))
    }

    /// The builder of a file that has declared nothing yet, with the aliases of `aliases` in
    /// force (the initializer rule, [`super::alias`]).
    pub fn with_aliases(
        modules: Arc<dyn ModuleSource>,
        aliases: Arc<AliasesInForce>,
    ) -> FileParsers {
        let grammar = modules.parsers().grammar().clone();
        let imported = ImportedCompile::new(&grammar, &aliases).map(Arc::new);
        let source = FileSource::imported_only(grammar, aliases);
        FileParsers {
            compiler: Compiler::new(EngineAlgebra, source.clone()),
            source,
            modules,
            own_entries: Arc::new(HashMap::new()),
            cache: Mutex::new(HashMap::new()),
            imported,
        }
    }

    /// The same builder compiling every imported parser with every alias of the source (the
    /// planted fault `ImportedEveryAlias`).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fn without_imported_compile(mut self) -> FileParsers {
        self.imported = None;
        self
    }

    /// The builder after a command's effect: its constants (descriptions as `ConstDef::Descr`,
    /// parser-typed definitions as their walked body), its categories and its registrations.
    pub fn with_effect(&self, effect: &CommandEffect) -> FileParsers {
        let mut own = (*self.source.own).clone();
        let mut own_leading = (*self.source.own_leading).clone();
        let mut own_categories = (*self.source.own_categories).clone();
        let mut own_mappings = (*self.source.own_mappings).clone();
        let mut own_entries = (*self.own_entries).clone();
        for c in &effect.constants {
            match &c.value {
                ConstValue::Descr { trailing, tree } => {
                    own.insert(
                        c.name.clone(),
                        ConstDef::Descr {
                            trailing: *trailing,
                            tree: tree.clone(),
                        },
                    );
                }
                ConstValue::Parser(def) => {
                    let value = match (&def.record.params, &def.record.body) {
                        (Some(params), Some(body)) => ConstDef::Expr {
                            params: Arc::from(params.clone()),
                            body: Arc::new(body.clone()),
                        },
                        _ => ConstDef::Native,
                    };
                    own.insert(c.name.clone(), value);
                    own_leading.insert(c.name.clone(), !def.sig.trailing);
                }
                ConstValue::Mapping(record) => {
                    own_mappings.insert(c.name.clone(), record.clone());
                }
                ConstValue::Category | ConstValue::Scalar(_) | ConstValue::MappingType => {}
            }
        }
        for cat in &effect.categories {
            own_categories.insert(cat.name.clone());
        }
        for reg in &effect.parsers {
            own_entries.insert((reg.cat.clone(), reg.decl.clone()), reg.tree.clone());
        }
        let source = FileSource {
            grammar: self.source.grammar.clone(),
            own: Arc::new(own),
            own_leading: Arc::new(own_leading),
            own_categories: Arc::new(own_categories),
            own_mappings: Arc::new(own_mappings),
            aliases: self.source.aliases.clone(),
        };
        FileParsers {
            compiler: Compiler::new(EngineAlgebra, source.clone()),
            source,
            modules: self.modules.clone(),
            own_entries: Arc::new(own_entries),
            cache: Mutex::new(HashMap::new()),
            imported: self.imported.clone(),
        }
    }

    /// The definition of a constant, the file's own or an imported one.
    pub(crate) fn const_def(&self, name: &Name) -> Option<ConstDef> {
        self.source.const_def(name)
    }

    /// Whether `name` is a constant the file declared.
    pub fn is_own_const(&self, name: &Name) -> bool {
        self.source.own.contains_key(name)
    }
}

impl ParserBuilder for FileParsers {
    /// A registration of the file: its description compiled by the file's compiler (`addParser`
    /// files a non-builtin parser as compiled); any other: the toolchain's parser.
    fn entry_parser(&self, spec: &EntrySpec) -> Result<Parser, ParserConstError> {
        let key = (spec.cat.clone(), spec.decl.clone());
        let Some(tree) = self.own_entries.get(&key) else {
            let shared = || self.modules.parsers().entry_parser(spec);
            return match &self.imported {
                Some(imported) => imported.entry_parser(spec, &shared),
                None => shared(),
            };
        };
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&key)
        {
            return hit.clone();
        }
        let compiled = self
            .compiler
            .compile_descr(tree)
            .map_err(|e| ParserConstError::Failed {
                decl_name: spec.decl.clone(),
                message: e.to_string(),
            });
        self.cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, compiled.clone());
        compiled
    }

    fn alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.source.aliases.get(alias, &**self.modules.parsers())
    }

    fn builtin_alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.source
            .aliases
            .builtin(alias, &**self.modules.parsers())
    }

    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        if !self.is_own_const(decl_name) {
            if let Some(r) = self
                .imported
                .as_ref()
                .and_then(|i| i.parser_of_const(decl_name))
            {
                return r;
            }
            return self.modules.parsers().eval_parser_const(decl_name);
        }
        self.compiler
            .parser_of_const(decl_name)
            .map(|(leading, parser)| ParserConst { leading, parser })
            .map_err(|e| ParserConstError::Failed {
                decl_name: decl_name.clone(),
                message: e.to_string(),
            })
    }

    fn toolchain_parser(&self, app: &ToolchainApp) -> ParserFn {
        self.modules.parsers().toolchain_parser(app)
    }
}

/// **The snapshot**: everything the parser of the next command depends on (see the
/// [module documentation](self)). `Send + Sync`; a clone is a few reference counts.
#[derive(Clone, Debug)]
pub struct FrontendState {
    /// Lean's `ModuleParserState` after the previous command.
    pub parser_state: ModuleParserState,
    /// Lean's `Command.State.scopes` (options, namespace, open declarations), the namespaces and
    /// the file's declarations.
    pub scopes: ContextTracker,
    /// The parser extension's state stack.
    pub parser_ext: ParserStateStack,
    /// The state after the header (shared by every snapshot of the file).
    pub imported: Arc<HeaderState>,
    /// The parser-typed constants: those of the modules with data and the file's own.
    pub consts: Arc<ConstTable>,
    /// What the evaluator of parser-typed definitions knows of the file's own constants.
    pub own_consts: Arc<FileConsts>,
    /// The parsers of the file's own registrations.
    pub parsers: Arc<FileParsers>,
    /// The node kinds of the file's own registrations, with the kind of the command that
    /// registered each (which says how a command of that kind is elaborated).
    pub own_kinds: Arc<HashMap<Name, Name>>,
    /// The node kinds inside the parsers the file registered, whatever became of the scope of the
    /// registration (`addSyntaxNodeKind`, step S4w, part B, entry S4w-73).
    pub(crate) own_node_kinds: Arc<HashSet<Name>>,
    /// The node kinds inside the parsers of the imports that are not active, collected at the
    /// first question of the file.
    pub(crate) imported_kinds: Arc<std::sync::OnceLock<super::driver::kinds::ImportedKinds>>,
    /// The number of parser registrations the file made so far (the `reg_index` of the next,
    /// and its place in the in-file part of the scoped index).
    pub own_registrations: u32,
    /// The constants the command handlers declared (`env.contains` for the handlers: generated
    /// names such as a `syntax` command's parser declaration, which the tracker does not see).
    pub handler_consts: Arc<HashSet<Name>>,
    /// Whether each open scope has section variables (`variable`; what the handlers of
    /// parser-typed definitions ask, [`crate::command::pdef::vars`]).
    pub section_vars: SectionVars,
    /// The number of the next command (0-based, the header excluded).
    pub next_index: usize,
    /// `None` while the state is known to be Lean's; else the first command whose effect is not
    /// known, kept to the end of the file.
    pub unknown: Option<StateGap>,
    /// The main module.
    pub main_module: Name,
    /// The macros and elaborators the file declared for its own command kinds.
    pub(crate) own_rules: Arc<super::rules::OwnRules>,
    /// The macros and elaborators the imports add, and the command kinds they register
    /// (classes 1 to 3 of the no-handler rule, [`super::cmdkinds`]).
    pub(crate) imported_rules: Arc<super::cmdkinds::ImportedRules>,
    /// The macro scope of the next expansion of a command macro (the driver's counter; Lean's
    /// `nextMacroScope` advances with every elaboration step and is not followed).
    pub(crate) next_macro_scope: u64,
    /// The macro scope contexts the file's commands used (`usedQuotCtxts`, the numbers `idx` of
    /// `<main module>.<idx>._hygCtx`, [`super::hygiene`]).
    pub(crate) used_quot_ctxts: Arc<std::collections::BTreeSet<u64>>,
    /// The public part of the environment of a `module` file (`None` for any other file),
    /// which the commands elaborated with exporting on read.
    pub(crate) export_view: Option<Arc<super::exporting::ExportView>>,
    /// The file's own parser-typed constants whose IR phases are run time only (`getIRPhases`,
    /// `Lean/Compiler/MetaAttr.lean`, lines 75-91: in a `module` file, a declaration not marked
    /// `meta` and outside a `meta section`); a `syntax` names one only with "must be marked or
    /// imported as `meta`".
    pub(crate) runtime_own: Arc<std::collections::HashSet<Name>>,
    /// The file's own constants whose declared type the port reads exactly as an elaborated
    /// type that is not one of the four parser types (step S4l, entry 2: Lean's `isParser`,
    /// `Lean/Parser/Extension.lean:803-808`, answers "no" for them); every other own constant
    /// outside the constant table is undecided ([`crate::env::StackEval`]).
    pub(crate) not_parsers: Arc<std::collections::HashSet<Name>>,
    /// The constants of the file's declarations in doubt for their section variables (step
    /// S4m, entry 2): not entered in the constant table; a `syntax` whose parser name resolves
    /// to one is a gap, not Lean's "unknown parser" (Lean may register it).
    pub(crate) section_var_doubts: Arc<std::collections::HashSet<Name>>,
    /// The structures, inductive types and classes the file declared (step S4n, entry 4: a
    /// rigid head no goal of the toolchain's terms names; recorded in
    /// [`super::summary::ModuleSummary::user_types`]).
    pub(crate) own_user_types: Arc<std::collections::HashSet<Name>>,
    /// The first instance of the file whose conclusion is not shown harmless (step S4n, entry
    /// 4), in force from its command on (`scoped` and `local` ones too: the wide side).
    pub(crate) own_foreign_instance: Option<String>,
    /// The first `attribute [class]` command of the file (step S4p, entry 2), in force from its
    /// command on: `addClass` (`Lean/Class.lean:167-178`) makes any inductive type or axiom a
    /// class, a toolchain one too (Mathlib's `attribute [class] WellFounded`), so after it the
    /// class table no longer shows a toolchain head no class.
    pub(crate) class_attribute_by_hand: Option<String>,
    /// The modules whose instances are certainly in force in the file and in every importer
    /// (step S4q, finding C1, [`crate::frontend::classes::exported_closure`]): the narrowing of
    /// the class table is decided over the toolchain instances of these modules.
    pub(crate) narrowing_modules: Arc<std::collections::HashSet<Name>>,
    /// What the commands so far export to the file's importers ([`super::export`]).
    pub(crate) exports: Arc<super::export::ExportLog>,
    /// The hatches of text evaluation the import closure declared (step S4h,
    /// [`super::summary::ModuleSummary::text_eval_hatches`]), in Lean's import order.
    pub(crate) imported_hatches: Arc<Vec<super::summary::SummaryTextHatch>>,
    /// Whether the run passes over user code ([`super::Frontend::assume_user_code`]; recorded
    /// in [`super::summary::ModuleSummary::assumed_user_code`]).
    pub(crate) assumes_user_code: bool,
}

impl FrontendState {
    /// **The status of the state** (step S4j, D3.5): [`CommandStatus::Known`] iff
    /// [`FrontendState::unknown`] is `None`; [`CommandStatus::Assumed`] iff it holds
    /// [`StateGapCause::UserCodeAssumed`] (only under [`super::Frontend::assume_user_code`]);
    /// [`CommandStatus::Gap`] otherwise.
    ///
    /// ```
    /// use oxilean_syntax::frontend::{CommandStatus, FileConfig, Frontend};
    /// let file = "@[term_elab foo] def f : Nat := 1\ndef g := 2\n";
    /// let plain = Frontend::toolchain().expect("shipped data");
    /// let out = plain.parse_file(file, &FileConfig::plain("A.lean"));
    /// assert!(matches!(out.commands[1].after.status(), CommandStatus::Gap(_)));
    /// let trusting = Frontend::toolchain().expect("shipped data").assume_user_code(true);
    /// let out = trusting.parse_file(file, &FileConfig::plain("A.lean"));
    /// assert!(matches!(out.header.after.status(), CommandStatus::Known));
    /// assert!(matches!(out.commands[1].after.status(), CommandStatus::Assumed(_)));
    /// assert!(out.commands[1].after.unknown.is_some()); // never read as known
    /// ```
    pub fn status(&self) -> CommandStatus<'_> {
        match &self.unknown {
            None => CommandStatus::Known,
            Some(g) if matches!(g.cause, StateGapCause::UserCodeAssumed { .. }) => {
                CommandStatus::Assumed(g)
            }
            Some(g) => CommandStatus::Gap(g),
        }
    }

    /// The environment the parser reads: the top state of the stack, the scoped index, the
    /// namespaces and declarations of the tracker, the constants, the file's parsers.
    pub fn env(&self, activation_failures: Arc<AtomicU64>) -> StateEnv {
        let builder: Arc<dyn ParserBuilder> = self.parsers.clone();
        let mut env = StateEnv::new(
            self.parser_ext.top().clone(),
            self.parser_ext.scoped().clone(),
            self.scopes.namespaces().clone(),
            self.consts.clone(),
            self.main_module.clone(),
            builder,
        )
        .with_activation_failures(activation_failures);
        env.import_all_modules = self.imported.env.import_all_modules.clone();
        env.decls = Some(self.scopes.declarations().clone());
        env
    }

    /// `pmctx` as `Language/Lean.lean:595-598` builds it: the environment and the head scope's
    /// options, namespace and open declarations.
    pub fn module_context(&self) -> ParserModuleContext {
        self.scopes
            .module_context(Arc::new(self.env(Arc::new(AtomicU64::new(0)))))
    }

    /// The constant table with the file's own parser-typed constants of `effect` added.
    pub(crate) fn consts_with(&self, effect: &CommandEffect) -> Arc<ConstTable> {
        let mut added = Vec::new();
        for c in &effect.constants {
            let info = match &c.value {
                ConstValue::Descr { trailing, .. } => ParserConstInfo {
                    module: None,
                    is_descr: true,
                    leading: !trailing,
                },
                ConstValue::Parser(def) => ParserConstInfo {
                    module: None,
                    is_descr: false,
                    leading: !def.sig.trailing,
                },
                _ => continue,
            };
            added.push((c.name.clone(), info));
        }
        if added.is_empty() {
            return self.consts.clone();
        }
        let mut table = (*self.consts).clone();
        for (name, info) in added {
            table.insert(name, info);
        }
        Arc::new(table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::summary::{ModuleSummary, SummaryStatus};
    use crate::frontend::{FileConfig, FileOutput, Frontend};

    fn run(frontend: &Frontend, text: &str, module: &str) -> FileOutput {
        let mut config = FileConfig::plain(&format!("{module}.lean"));
        config.main_module = Name::dotted(module);
        frontend.parse_file(text, &config)
    }

    /// The status after each command, in words: `K` known, `A<n>` assumed with the count, `G`
    /// a gap.
    fn statuses(out: &FileOutput) -> Vec<String> {
        std::iter::once(&out.header.after)
            .chain(out.commands.iter().map(|c| &c.after))
            .map(|s| match s.status() {
                CommandStatus::Known => "K".to_owned(),
                CommandStatus::Assumed(g) => match &g.cause {
                    StateGapCause::UserCodeAssumed { count, .. } => format!("A{count}"),
                    other => format!("bad {other:?}"),
                },
                CommandStatus::Gap(_) => "G".to_owned(),
            })
            .collect()
    }

    /// The files of the status check: the text and the statuses with and without the opt-in
    /// (header first, the end of input last).
    const FILES: &[(&str, &[&str], &[&str])] = &[
        // Toolchain only: known either way.
        ("def a := 1\n", &["K", "K", "K"], &["K", "K", "K"]),
        // A registration, then a door: assumed with two causes.
        (
            "@[term_elab foo] def f : Nat := 1\ndef g := 2\n#eval g\n",
            &["K", "G", "G", "G", "G"],
            &["K", "A1", "A1", "A2", "A2"],
        ),
        // An own elaborator registered (user code), then a command it elaborates: that
        // command's effect is not followed (`ElabCommandEffectUnknown`), a real gap that
        // replaces the assumed cause.
        (
            "elab \"uc_e\" : command => pure ()\nuc_e\ndef x := 1\n",
            &["K", "G", "G", "G", "G"],
            &["K", "A1", "G", "G", "G"],
        ),
    ];

    /// The differences from the expected statuses (empty when all hold).
    fn status_differences(with_fault: &dyn Fn(Frontend) -> Frontend) -> Vec<String> {
        let mut out = Vec::new();
        for (text, plain, assumed) in FILES {
            for (assume, expected) in [(false, plain), (true, assumed)] {
                let frontend = with_fault(
                    Frontend::toolchain()
                        .expect("shipped data")
                        .assume_user_code(assume),
                );
                let got = statuses(&run(&frontend, text, "A"));
                if got != *expected {
                    out.push(format!(
                        "{text:?} assume={assume}: {got:?}, expected {expected:?}"
                    ));
                }
                // An assumed state is never `None`.
                let out_run = run(&frontend, text, "A");
                for c in &out_run.commands {
                    if matches!(c.after.status(), CommandStatus::Assumed(_))
                        && c.after.unknown.is_none()
                    {
                        out.push(format!("{text:?}: assumed with unknown None"));
                    }
                }
            }
        }
        out
    }

    /// **`status()`**: Known iff `unknown` is `None`, Assumed iff it holds `UserCodeAssumed`,
    /// a real gap replaces the assumed cause; without the opt-in the first gap wins as before.
    #[test]
    fn status_follows_the_opt_in() {
        let d = status_differences(&|f| f);
        assert!(d.is_empty(), "{}", d.join("\n"));
    }

    /// The planted fault `AssumedCountedKnown` (the assumed cause leaves `unknown` as `None`)
    /// is caught by the status check.
    #[cfg(feature = "instrument-faults")]
    #[test]
    fn planted_assumed_counted_known_is_caught() {
        let d = status_differences(&|f| {
            f.with_fault(crate::frontend::FrontendFault::AssumedCountedKnown)
        });
        assert!(d.iter().any(|l| l.contains("assume=true")), "{d:?}");
    }

    /// The opt-in changes the recorded cause only: every tree, range and parser position is the
    /// same with and without it.
    #[test]
    fn the_opt_in_computes_the_same_state() {
        let text = "@[term_elab foo] def f : Nat := 1\nsyntax \"uc_tok\" : term\n#eval 1\ndef y := uc_tok\n";
        let plain = run(&Frontend::toolchain().expect("shipped data"), text, "A");
        let trusting = run(
            &Frontend::toolchain()
                .expect("shipped data")
                .assume_user_code(true),
            text,
            "A",
        );
        assert_eq!(plain.commands.len(), trusting.commands.len());
        for (p, t) in plain.commands.iter().zip(&trusting.commands) {
            assert_eq!(
                crate::canon::print(&p.output.syntax),
                crate::canon::print(&t.output.syntax)
            );
            assert_eq!(p.range, t.range);
            assert_eq!(p.after.parser_state.pos, t.after.parser_state.pos);
        }
    }

    /// `fold_gap`: the first real gap wins over an assumed cause and stays; assumed causes
    /// accumulate, a repeated cause counts once per step.
    #[test]
    fn fold_gap_rules() {
        let door = || AssumedUserCode::RunAt(Name::dotted("Lean.Parser.Command.eval"));
        let mut g = None;
        fold_gap(&mut g, Some(0), None, vec![door(), door()], false);
        assert!(matches!(
            &g,
            Some(StateGap {
                command_index: Some(0),
                cause: StateGapCause::UserCodeAssumed { count: 1, .. }
            })
        ));
        fold_gap(&mut g, Some(1), None, vec![door()], false);
        assert!(matches!(
            &g,
            Some(StateGap {
                command_index: Some(0),
                cause: StateGapCause::UserCodeAssumed { count: 2, .. }
            })
        ));
        let real = StateGapCause::MacroNotExpanded(Name::mk_simple("m"));
        fold_gap(&mut g, Some(2), Some(real.clone()), vec![door()], false);
        assert_eq!(
            g,
            Some(StateGap {
                command_index: Some(2),
                cause: real.clone()
            })
        );
        fold_gap(
            &mut g,
            Some(3),
            Some(StateGapCause::OpenInParserNotBuilt),
            vec![],
            false,
        );
        assert_eq!(g.as_ref().map(|g| &g.cause), Some(&real));
        // The planted fault: nothing recorded.
        let mut k = None;
        fold_gap(&mut k, Some(0), None, vec![door()], true);
        assert_eq!(k, None);
    }

    /// A module run under the opt-in whose only gaps are user code is `Assumed`; its importer
    /// reads it as `UserCodeAssumed` under the opt-in and as `ImportedSummaryPartial` without.
    #[test]
    fn assumed_summaries_and_their_importers() {
        use crate::frontend::layered::{Layered, ModuleSource};
        let trusting = Frontend::toolchain()
            .expect("shipped data")
            .assume_user_code(true);
        let m = run(
            &trusting,
            "def v := 1\n#eval v\nsyntax \"m_tok\" : term\n",
            "M",
        );
        let summary = ModuleSummary::of_run(&m);
        assert!(summary.assumed_user_code);
        assert_eq!(
            summary.status,
            SummaryStatus::Assumed {
                first_command: Some(1),
                entry: format!(
                    "{:?}",
                    AssumedUserCode::RunAt(Name::dotted("Lean.Parser.Command.eval"))
                ),
            }
        );
        let text = summary.to_json().expect("serializes");
        assert_eq!(ModuleSummary::from_json(&text).as_ref(), Ok(&summary));
        // The plain run of the same module: the same contents, the status `Partial`.
        let plain = ModuleSummary::of_run(&run(
            &Frontend::toolchain().expect("shipped data"),
            "def v := 1\n#eval v\nsyntax \"m_tok\" : term\n",
            "M",
        ));
        assert!(!plain.assumed_user_code);
        assert!(matches!(plain.status, SummaryStatus::Partial { .. }));
        assert_eq!(plain.parsers, summary.parsers);
        let source = || -> Arc<dyn ModuleSource> {
            let toolchain = crate::frontend::toolchain::Toolchain::shipped().expect("shipped data");
            Arc::new(Layered::new(toolchain, vec![summary.clone()]).expect("the summary"))
        };
        let importer = "import M\ndef w := m_tok\n";
        let with = run(
            &Frontend::new(source()).assume_user_code(true),
            importer,
            "I",
        );
        match with.header.after.status() {
            CommandStatus::Assumed(g) => assert!(matches!(
                &g.cause,
                StateGapCause::UserCodeAssumed {
                    first: AssumedUserCode::ImportedAssumed { .. },
                    count: 1
                }
            )),
            other => panic!("{other:?}"),
        }
        assert!(with.commands[0].output.messages.is_empty());
        let without = run(&Frontend::new(source()), importer, "I");
        match without.header.after.status() {
            CommandStatus::Gap(g) => assert!(
                matches!(&g.cause, StateGapCause::ImportedSummaryPartial { module, cause }
                    if *module == Name::mk_simple("M") && cause.starts_with("UserCodeAssumed")),
                "{g:?}"
            ),
            other => panic!("{other:?}"),
        }
    }
}
