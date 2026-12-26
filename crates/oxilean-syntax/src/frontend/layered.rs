//! **Where imported modules come from** (design W11, M2 and M4): the toolchain shipped in the
//! crate, and summaries of other modules a caller supplies ([`Layered`]).
//!
//! [`ModuleSource`] is what the state after a header reads
//! ([`super::header::HeaderState::build_from`]): the import graph, which modules have a summary,
//! what each module contributes when its data is loaded ([`ModuleData`], made from its
//! [`ModuleSummary`]), the namespaces and declarations of every module, and the parsers that
//! compile the registrations. The builtin part (Lean's own initialisation: builtin categories,
//! builtin parser registrations, builtin aliases, the header parser) is never in a summary; every
//! source has the [`Toolchain`] under it for that part.
//!
//! [`Layered`] puts summaries over the toolchain (Mathlib's modules, a user's project; a
//! WebAssembly user reads the summaries it needs from files). The parsers of the summaries are
//! compiled once per [`Layered`] by one compiler over the toolchain's grammar and one layer made
//! from every summary: a parser-typed constant is found by its name, as Lean finds it in the
//! importing environment. Two summaries that define the same constant or register the same
//! (category, declaration) cannot be in one Lean environment; [`Layered::duplicates`] lists them
//! (the first one is compiled).
//!
//! ```
//! use oxilean_syntax::api::CommandParser;
//! use oxilean_syntax::frontend::header::HeaderState;
//! use oxilean_syntax::frontend::imports::HeaderSyntax;
//! use oxilean_syntax::frontend::layered::Layered;
//! use oxilean_syntax::frontend::summary::{
//!     ModuleSummary, SummaryImport, SummaryParser, SummaryScope,
//! };
//! use oxilean_syntax::frontend::toolchain::Toolchain;
//! use oxilean_syntax::grammar::{DescrTree, Tree};
//! use oxilean_syntax::name::Name;
//! use oxilean_syntax::parser::{InputContext, ParserEnv};
//!
//! // A module `My.Tok` that imports `Init` and registers `syntax "w11tok" : term`.
//! let mut summary = ModuleSummary::new(Name::dotted("My.Tok"), false);
//! summary.imports.push(SummaryImport::plain(Name::dotted("Init")));
//! let kind = Name::dotted("My.termW11tok");
//! summary.parsers.push(SummaryParser {
//!     cat: Name::dotted("term"),
//!     decl: kind.clone(),
//!     kind: Some(kind.clone()),
//!     leading: true,
//!     prec: None,
//!     lhs_prec: None,
//!     prio: 1000,
//!     origin: "descr".to_owned(),
//!     scope: SummaryScope::Global,
//!     reg_index: 0,
//!     decl_module: Name::dotted("My.Tok"),
//!     file: String::new(),
//!     line: None,
//!     refs: Vec::new(),
//!     tree_form: "descr".to_owned(),
//!     tree: Tree::Descr(DescrTree::Node {
//!         kind: kind.clone(),
//!         prec: 1024,
//!         p: Box::new(DescrTree::Symbol { val: "w11tok".to_owned() }),
//!     }),
//! });
//! let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
//! let source = Layered::new(toolchain.clone(), vec![summary]).expect("the summaries layer");
//! let input = InputContext::new("import My.Tok\n", "Use.lean");
//! let header = toolchain.frontend().parse_header(&input);
//! let state = HeaderState::build_from(&source, &HeaderSyntax::read(&header.syntax), Name::dotted("Use"));
//! assert!(state.issues.is_empty());
//! assert!(state.env.token_table().values().iter().any(|t| t.to_string() == "w11tok"));
//! let term = state.env.category(&Name::dotted("term")).expect("the term category");
//! assert!(term.kinds.iter().any(|k| *k == kind));
//! ```

use super::alias::SummaryAliasEntry;
use super::summary::{ModuleSummary, SummaryScope};
use super::toolchain::{CategoryEntry, ModuleData, Toolchain};
use super::FrontendError;
use crate::engine::core_env::CoreParsers;
use crate::env::decls::{DeclFlags, ModuleDecls};
use crate::env::{CategoryDecl, EntryScope, EntrySpec, ModuleNamespaces, ParserConstInfo};
use crate::grammar::{ConstRecord, Grammar, GrammarLayer, LayerKind};
use crate::module::{Import, ImportGraph};
use crate::name::Name;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

/// **A source of imported modules** (see the [module documentation](self)).
pub trait ModuleSource: Send + Sync {
    /// The toolchain under the source: the builtin part, the header parser.
    fn toolchain(&self) -> &Toolchain;
    /// The import graph of every module the source knows.
    fn import_graph(&self) -> &dyn ImportGraph;
    /// Whether the header of `module` says `module`; `None` for a module the source does not
    /// know.
    fn is_module(&self, module: &Name) -> Option<bool>;
    /// Whether some module of the source has the root `root` (Lean's search path has a
    /// directory or `.olean` for it: an unknown module under it is a missing object file, not an
    /// unknown module prefix).
    fn knows_root(&self, root: &Name) -> bool;
    /// What `module` contributes when its data is loaded (`None`: nothing).
    fn module_data(&self, module: &Name) -> Option<&ModuleData>;
    /// Whether the source has the data of `module` (a toolchain module outside the shipped
    /// closure has its edges but not its data).
    fn has_data_of(&self, module: &Name) -> bool;
    /// Whether what the source says about `module` is the toolchain's own data: the crate ships
    /// it, or no summary was layered for a module only the toolchain's import graph knows (its
    /// absence is the header gap `data_not_shipped`). `false` for a summary a caller layers for
    /// such a module (`Layered::new` allows one for the modules without shipped data): it was
    /// read from text, like the summary of any module outside the toolchain (step S4v, eighth
    /// run, finding B-F2).
    ///
    /// ```
    /// use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
    /// use oxilean_syntax::frontend::summary::ModuleSummary;
    /// use oxilean_syntax::frontend::toolchain::Toolchain;
    /// use oxilean_syntax::name::Name;
    /// let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    /// let lake_all = Name::dotted("Lake.All");
    /// assert!(toolchain.is_toolchain_module(&Name::dotted("Init.Prelude")));
    /// assert!(toolchain.is_toolchain_module(&lake_all));
    /// let summary = ModuleSummary::new(lake_all.clone(), false);
    /// let layered = Layered::new(toolchain, vec![summary]).expect("the summary layers");
    /// assert!(!layered.is_toolchain_module(&lake_all));
    /// ```
    fn is_toolchain_module(&self, module: &Name) -> bool {
        let toolchain = self.toolchain();
        toolchain.has_data_of(module)
            || (toolchain.graph().get(module).is_some() && self.summary(module).is_none())
    }

    /// The summary of `module`, when the source has one.
    fn summary(&self, module: &Name) -> Option<Arc<ModuleSummary>>;
    /// The namespaces each module registers.
    fn namespaces(&self) -> &Arc<ModuleNamespaces>;
    /// The declarations of every module.
    fn decls(&self) -> Result<Arc<ModuleDecls>, FrontendError>;
    /// The parsers of every registration the source has, compiled once each.
    fn parsers(&self) -> &Arc<CoreParsers>;
    /// The parser aliases the summaries of the source register (their initializers'), in the
    /// order of the summaries; the toolchain's builtin aliases are not among them. Which are in
    /// force in a file: [`super::alias::AliasesInForce`].
    fn summary_aliases(&self) -> &[SummaryAliasEntry] {
        &[]
    }
    /// The `meta` mark of a parser-typed constant a summary declares (`isMarkedMeta`), with the
    /// module that declares it: `Some((module, None))` when the summary does not say.
    fn summary_const_mark(&self, name: &Name) -> Option<(&Name, Option<bool>)> {
        let _ = name;
        None
    }
    /// Whether `module` defines a parser-typed constant or registers a (category, declaration)
    /// that another summary of the source defines too ([`Duplicates`]): such summaries cannot
    /// be in one Lean environment, and a file that loads one of them may read the other's
    /// definition.
    fn defines_duplicate(&self, module: &Name) -> bool {
        let _ = module;
        false
    }
}

impl ModuleData {
    /// What a module with `summary` contributes when its data is loaded: its global and scoped
    /// registrations by `reg_index`, its categories, its parser-typed constants.
    pub fn of_summary(summary: &ModuleSummary) -> ModuleData {
        let mut data = ModuleData::default();
        for c in &summary.categories {
            data.categories.push(CategoryEntry {
                name: c.name.clone(),
                decl: CategoryDecl {
                    decl_name: c.decl.clone(),
                    behavior: c.behavior,
                },
                builtin: false,
            });
        }
        for p in &summary.parsers {
            let scope = match &p.scope {
                SummaryScope::Global => EntryScope::Global,
                SummaryScope::Scoped(ns) => EntryScope::Scoped(ns.clone()),
            };
            let spec = Arc::new(EntrySpec {
                cat: p.cat.clone(),
                decl: p.decl.clone(),
                leading: p.leading,
                prio: p.prio,
                scope,
                reg_module: summary.module.clone(),
                reg_index: Some(p.reg_index),
                builtin: false,
            });
            match p.scope {
                SummaryScope::Global => data.global.push(spec),
                SummaryScope::Scoped(_) => data.scoped.push(spec),
            }
        }
        data.global.sort_by_key(|s| s.reg_index);
        data.scoped.sort_by_key(|s| s.reg_index);
        for c in &summary.consts {
            let record = ConstRecord {
                name: c.name.clone(),
                module: summary.module.clone(),
                ty: c.ty.clone(),
            };
            data.consts.push((
                c.name.clone(),
                ParserConstInfo {
                    module: Some(summary.module.clone()),
                    is_descr: record.is_descr(),
                    leading: record.is_leading(),
                },
            ));
        }
        data
    }
}

/// What two summaries of one [`Layered`] both define (not possible in one Lean environment).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Duplicates {
    /// (category, declaration) registered by more than one summary.
    pub parser_keys: Vec<(Name, Name)>,
    /// Definitions (`def` records) of the same constant in more than one summary.
    pub defs: Vec<Name>,
    /// Parser aliases registered by more than one summary.
    pub aliases: Vec<Name>,
}

/// **Summaries over the toolchain** (see the [module documentation](self)).
pub struct Layered {
    toolchain: Arc<Toolchain>,
    summaries: HashMap<Name, Arc<ModuleSummary>>,
    data: HashMap<Name, ModuleData>,
    graph: HashMap<Name, Vec<Import>>,
    roots: HashSet<Name>,
    namespaces: Arc<ModuleNamespaces>,
    decls: OnceLock<Result<Arc<ModuleDecls>, FrontendError>>,
    parsers: Arc<CoreParsers>,
    duplicates: Duplicates,
    aliases: Vec<SummaryAliasEntry>,
    marks: HashMap<Name, (Name, Option<bool>)>,
    duplicate_modules: HashSet<Name>,
}

impl std::fmt::Debug for Layered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layered")
            .field("summaries", &self.summaries.len())
            .field("duplicates", &self.duplicates)
            .finish_non_exhaustive()
    }
}

impl Layered {
    /// The summaries over `toolchain`. A summary of a toolchain module whose data the crate ships
    /// is refused (the toolchain's own records are Lean's); a summary of one of the toolchain
    /// modules whose data is not shipped supplies that data.
    pub fn new(
        toolchain: Arc<Toolchain>,
        summaries: impl IntoIterator<Item = ModuleSummary>,
    ) -> Result<Layered, FrontendError> {
        let mut by_module: HashMap<Name, Arc<ModuleSummary>> = HashMap::new();
        let mut order: Vec<Name> = Vec::new();
        for s in summaries {
            if toolchain.builtin_position(&s.module).is_some() {
                return Err(FrontendError::Data(format!(
                    "a summary of the toolchain module {} (its data is shipped)",
                    s.module
                )));
            }
            if by_module.contains_key(&s.module) {
                return Err(FrontendError::Data(format!(
                    "two summaries of the module {}",
                    s.module
                )));
            }
            order.push(s.module.clone());
            by_module.insert(s.module.clone(), Arc::new(s));
        }
        let mut layer = GrammarLayer::new(LayerKind::Mathlib);
        let mut graph = HashMap::new();
        let mut data = HashMap::new();
        let mut roots: HashSet<Name> = toolchain
            .graph()
            .modules()
            .iter()
            .map(|m| m.module.get_root())
            .collect();
        let mut namespaces = (**toolchain.namespaces()).clone();
        for module in &order {
            let Some(s) = by_module.get(module) else {
                continue;
            };
            let lines = s
                .layer_lines()
                .map_err(|e| FrontendError::Data(e.to_string()))?;
            layer
                .add_text(&lines)
                .map_err(|e| FrontendError::Data(format!("summary of {module}: {e}")))?;
            graph.insert(module.clone(), s.import_list());
            data.insert(module.clone(), ModuleData::of_summary(s));
            roots.insert(module.get_root());
            namespaces.add(module, s.namespaces.iter().cloned());
        }
        let mut duplicates = Duplicates {
            parser_keys: layer.duplicate_keys().to_vec(),
            defs: layer.duplicate_defs().to_vec(),
            aliases: Vec::new(),
        };
        let mut grammar = Grammar::new();
        for l in toolchain.grammar().layers() {
            grammar.push_shared(l.clone());
        }
        grammar.push(layer);
        let parsers = Arc::new(CoreParsers::new(Arc::new(grammar)));
        let mut aliases = Vec::new();
        let mut alias_names: HashSet<Name> = HashSet::new();
        let mut marks = HashMap::new();
        for module in &order {
            let Some(s) = by_module.get(module) else {
                continue;
            };
            for a in &s.aliases {
                if !alias_names.insert(a.record.alias.clone())
                    && !duplicates.aliases.contains(&a.record.alias)
                {
                    duplicates.aliases.push(a.record.alias.clone());
                }
                aliases.push(SummaryAliasEntry::new(
                    module.clone(),
                    a.meta_initializer,
                    a.record.clone(),
                    &parsers,
                ));
            }
            for c in &s.consts {
                marks
                    .entry(c.name.clone())
                    .or_insert_with(|| (module.clone(), c.meta));
            }
        }
        let dup_defs: HashSet<&Name> = duplicates.defs.iter().collect();
        let dup_keys: HashSet<(&Name, &Name)> =
            duplicates.parser_keys.iter().map(|(c, d)| (c, d)).collect();
        let duplicate_modules: HashSet<Name> = by_module
            .values()
            .filter(|s| {
                s.defs.iter().any(|d| dup_defs.contains(&d.name))
                    || s.parsers
                        .iter()
                        .any(|p| dup_keys.contains(&(&p.cat, &p.decl)))
            })
            .map(|s| s.module.clone())
            .collect();
        Ok(Layered {
            toolchain,
            summaries: by_module,
            data,
            graph,
            roots,
            namespaces: Arc::new(namespaces),
            decls: OnceLock::new(),
            parsers,
            duplicates,
            aliases,
            marks,
            duplicate_modules,
        })
    }

    /// The number of summaries.
    pub fn len(&self) -> usize {
        self.summaries.len()
    }

    /// `true` when there is no summary.
    pub fn is_empty(&self) -> bool {
        self.summaries.is_empty()
    }

    /// What two summaries both define.
    pub fn duplicates(&self) -> &Duplicates {
        &self.duplicates
    }

    fn build_decls(&self) -> Result<Arc<ModuleDecls>, FrontendError> {
        let mut index = (*self.toolchain.decls()?).clone();
        let mut modules: Vec<&Name> = self.summaries.keys().collect();
        modules.sort();
        for module in modules {
            let Some(s) = self.summaries.get(module) else {
                continue;
            };
            let id = index.intern(module);
            for d in &s.decls {
                index.add_const(
                    id,
                    d.name.clone(),
                    DeclFlags {
                        protected: d.protected,
                        exported: d.exported,
                    },
                );
            }
            for e in &s.exports {
                index.add_alias(id, e.alias.clone(), e.target.clone());
            }
            for e in &s.possible_exports {
                index.add_possible_alias(id, e.alias.clone(), e.target.clone());
            }
            for e in &s.possible_export_sets {
                index.add_possible_alias_set(id, e.alias.clone(), e.targets.clone());
            }
        }
        Ok(Arc::new(index))
    }
}

impl ImportGraph for Layered {
    fn imports_of(&self, module: &Name) -> Option<&[Import]> {
        match self.graph.get(module) {
            Some(imports) => Some(imports),
            None => self.toolchain.graph().imports_of(module),
        }
    }
}

impl ModuleSource for Layered {
    fn toolchain(&self) -> &Toolchain {
        &self.toolchain
    }

    fn import_graph(&self) -> &dyn ImportGraph {
        self
    }

    fn is_module(&self, module: &Name) -> Option<bool> {
        match self.summaries.get(module) {
            Some(s) => Some(s.is_module),
            None => self.toolchain.graph().is_module(module),
        }
    }

    fn knows_root(&self, root: &Name) -> bool {
        self.roots.contains(root)
    }

    fn module_data(&self, module: &Name) -> Option<&ModuleData> {
        match self.data.get(module) {
            Some(data) => Some(data),
            None => self.toolchain.module_data(module),
        }
    }

    fn has_data_of(&self, module: &Name) -> bool {
        self.summaries.contains_key(module) || self.toolchain.has_data_of(module)
    }

    fn summary(&self, module: &Name) -> Option<Arc<ModuleSummary>> {
        match self.summaries.get(module) {
            Some(s) => Some(s.clone()),
            None => self.toolchain.summary(module),
        }
    }

    fn namespaces(&self) -> &Arc<ModuleNamespaces> {
        &self.namespaces
    }

    fn decls(&self) -> Result<Arc<ModuleDecls>, FrontendError> {
        self.decls.get_or_init(|| self.build_decls()).clone()
    }

    fn parsers(&self) -> &Arc<CoreParsers> {
        &self.parsers
    }

    fn summary_aliases(&self) -> &[SummaryAliasEntry] {
        &self.aliases
    }

    fn summary_const_mark(&self, name: &Name) -> Option<(&Name, Option<bool>)> {
        self.marks.get(name).map(|(m, mark)| (m, *mark))
    }

    fn defines_duplicate(&self, module: &Name) -> bool {
        self.duplicate_modules.contains(module)
    }
}
