//! **The snapshot of mode N** ([`FrontendState`]): everything the parser of the next command
//! depends on, as Lean keeps it between two commands (`ModuleParserState` and the parts of
//! `Command.State` the parser reads; `Lean/Language/Lean.lean:593-601`), and the parsers of the
//! file's own registrations ([`FileParsers`]).
//!
//! A snapshot is a value: cloning it costs reference counts, and parsing the next command from a
//! kept snapshot gives the same result as parsing it in the run that made the snapshot (an
//! editor resumes from the snapshot of the command before an edit).

use super::header::HeaderState;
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
    /// The header loads data the crate does not ship, or a parser of an import does not build
    /// ([`HeaderState::data_not_shipped`], [`super::header::HeaderIssue::ParserNotBuilt`]).
    HeaderNotKnown(String),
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
}

impl ConstSource for FileSource {
    fn const_def(&self, name: &Name) -> Option<ConstDef> {
        match self.own.get(name) {
            Some(def) => Some(def.clone()),
            None => self.grammar.const_def(name),
        }
    }

    fn alias(&self, alias: &Name) -> Option<AliasDef> {
        // A file's own `register_parser_alias` is in force only in its importers.
        self.grammar.alias(alias)
    }

    fn is_category(&self, cat: &Name) -> bool {
        self.own_categories.contains(cat) || self.grammar.is_category(cat)
    }

    fn mapping(&self, name: &Name) -> Option<Arc<MappingRecord>> {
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
    /// The builder of a file that has declared nothing yet.
    pub fn new(modules: Arc<dyn ModuleSource>) -> FileParsers {
        let source = FileSource {
            grammar: modules.parsers().grammar().clone(),
            own: Arc::new(HashMap::new()),
            own_leading: Arc::new(HashMap::new()),
            own_categories: Arc::new(HashSet::new()),
        };
        FileParsers {
            compiler: Compiler::new(EngineAlgebra, source.clone()),
            source,
            modules,
            own_entries: Arc::new(HashMap::new()),
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// The builder after a command's effect: its constants (descriptions as `ConstDef::Descr`,
    /// parser-typed definitions as their walked body), its categories and its registrations.
    pub fn with_effect(&self, effect: &CommandEffect) -> FileParsers {
        let mut own = (*self.source.own).clone();
        let mut own_leading = (*self.source.own_leading).clone();
        let mut own_categories = (*self.source.own_categories).clone();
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
        };
        FileParsers {
            compiler: Compiler::new(EngineAlgebra, source.clone()),
            source,
            modules: self.modules.clone(),
            own_entries: Arc::new(own_entries),
            cache: Mutex::new(HashMap::new()),
        }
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
            return self.modules.parsers().entry_parser(spec);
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
        self.modules.parsers().alias(alias)
    }

    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        if !self.is_own_const(decl_name) {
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
    /// The macro scope of the next expansion of a command macro (the driver's counter; Lean's
    /// `nextMacroScope` advances with every elaboration step and is not followed).
    pub(crate) next_macro_scope: u64,
    /// The public part of the environment of a `module` file (`None` for any other file),
    /// which the commands elaborated with exporting on read.
    pub(crate) export_view: Option<Arc<super::exporting::ExportView>>,
    /// The file's own parser-typed constants whose IR phases are run time only (`getIRPhases`,
    /// `Lean/Compiler/MetaAttr.lean`, lines 75-91: in a `module` file, a declaration not marked
    /// `meta` and outside a `meta section`); a `syntax` names one only with "must be marked or
    /// imported as `meta`".
    pub(crate) runtime_own: Arc<std::collections::HashSet<Name>>,
}

impl FrontendState {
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
