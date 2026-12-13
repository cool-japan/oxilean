//! **The toolchain as a source of modules**: the shipped data of `data/` grouped by module, so
//! that the state after a header can be built from the modules the header loads
//! ([`super::header::HeaderState::build`]).
//!
//! Every toolchain module is a [`ModuleSummary`] made from the shipped records, grouped by the
//! module that registers each record: the parser registrations (`reg_module`; the builtin ones
//! apart, they are in force in every file), the declared categories (`module`; the builtin ones
//! apart), the parser-typed constants and their definitions (`module`), the namespaces
//! (`core.namespaces.jsonl`) and the module's own header (`core.imports.jsonl`,
//! [`super::imports`]). What a module contributes to the state after a header
//! ([`ModuleData`]) is made from its summary, as for any other module
//! ([`super::layered::ModuleSource`]). The declarations of every module (`core.decls.txt`,
//! [`super::decls`]) are one shared index, read on first use ([`Toolchain::decls`]), and are not
//! repeated in the toolchain's summaries. The parsers are compiled on demand and once each, by
//! the same [`CoreParsers`] as [`crate::engine::core_env::core_engine`].
//!
//! ```
//! use oxilean_syntax::frontend::toolchain::Toolchain;
//! use oxilean_syntax::name::Name;
//!
//! let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
//! assert_eq!(toolchain.builtin_position(&Name::dotted("Init.Prelude")), Some(0));
//! assert_eq!(toolchain.graph().len(), 2_657);
//! ```

use super::decls;
use super::imports::ToolchainGraph;
use super::layered::ModuleSource;
use super::summary::{
    ModuleSummary, SummaryCategory, SummaryConst, SummaryImport, SummaryParser, SummaryScope,
};
use super::FrontendError;
use crate::engine::core_env::{core_namespaces, CoreParsers};
use crate::engine::EngineFrontend;
use crate::env::{CategoryDecl, EntrySpec, ModuleDecls, ModuleNamespaces, ParserConstInfo};
use crate::grammar::{embedded, Grammar, NamespacesRecord, Scope};
use crate::module::ImportGraph;
use crate::name::Name;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// A category registration with its module.
#[derive(Clone, Debug)]
pub struct CategoryEntry {
    /// The category.
    pub name: Name,
    /// Its declaration and behaviour.
    pub decl: CategoryDecl,
    /// Registered by Lean's own initialisation (`origin` `builtin`).
    pub builtin: bool,
}

/// What one module contributes when its data is loaded (made from its summary,
/// [`ModuleData::of_summary`]).
#[derive(Clone, Debug, Default)]
pub struct ModuleData {
    /// Its global, non-builtin parser registrations, by `reg_index`.
    pub global: Vec<Arc<EntrySpec>>,
    /// Its scoped parser registrations, by `reg_index`.
    pub scoped: Vec<Arc<EntrySpec>>,
    /// Its declared (non-builtin) categories.
    pub categories: Vec<CategoryEntry>,
    /// Its parser-typed constants.
    pub consts: Vec<(Name, ParserConstInfo)>,
}

/// The toolchain's data grouped by module, with the compiled parsers (see the
/// [module documentation](self)).
pub struct Toolchain {
    grammar: Arc<Grammar>,
    parsers: Arc<CoreParsers>,
    frontend: EngineFrontend,
    graph: ToolchainGraph,
    builtin_positions: HashMap<Name, u32>,
    builtin_entries: Vec<Arc<EntrySpec>>,
    builtin_categories: Vec<CategoryEntry>,
    modules: HashMap<Name, ModuleData>,
    summaries: HashMap<Name, Arc<ModuleSummary>>,
    namespaces: Arc<ModuleNamespaces>,
    decls: OnceLock<Result<Arc<ModuleDecls>, FrontendError>>,
}

impl std::fmt::Debug for Toolchain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Toolchain")
            .field("modules", &self.graph.len())
            .field("builtin_entries", &self.builtin_entries.len())
            .finish_non_exhaustive()
    }
}

/// The summary of `module` in `summaries`, made with the module's header when it is new.
fn summary_entry<'a>(
    summaries: &'a mut HashMap<Name, ModuleSummary>,
    graph: &ToolchainGraph,
    module: &Name,
) -> &'a mut ModuleSummary {
    summaries.entry(module.clone()).or_insert_with(|| {
        let mut s = ModuleSummary::new(module.clone(), graph.is_module(module).unwrap_or(false));
        if let Some(header) = graph.get(module) {
            s.imports = header.imports.iter().map(SummaryImport::from).collect();
        }
        s
    })
}

static SHIPPED: OnceLock<Result<Arc<Toolchain>, FrontendError>> = OnceLock::new();

impl Toolchain {
    /// The toolchain of the shipped data, built once per process.
    pub fn shipped() -> Result<Arc<Toolchain>, FrontendError> {
        SHIPPED
            .get_or_init(|| Toolchain::build().map(Arc::new))
            .clone()
    }

    fn build() -> Result<Toolchain, FrontendError> {
        let grammar =
            Arc::new(embedded::core_grammar().map_err(|e| FrontendError::Data(e.to_string()))?);
        let parsers = Arc::new(CoreParsers::new(grammar.clone()));
        let frontend =
            EngineFrontend::from_compiler(parsers.compiler(), &embedded::builtin_tokens())
                .map_err(|e| FrontendError::Engine(e.to_string()))?;
        let graph = ToolchainGraph::shipped()?;
        let builtin_positions: HashMap<Name, u32> = embedded::CORE_MODULES
            .lines()
            .filter(|l| !l.is_empty())
            .enumerate()
            .filter_map(|(i, m)| Some((Name::from_display(m).ok()?, u32::try_from(i).ok()?)))
            .collect();
        let mut builtin_entries = Vec::new();
        let mut builtin_categories = Vec::new();
        // Every module's exports as a summary (`ModuleSummary`), the builtin part apart: Lean's
        // own initialisation registers it in every file.
        let mut summaries: HashMap<Name, ModuleSummary> = HashMap::new();
        for layer in grammar.layers() {
            for cat in layer.categories() {
                // The toolchain declares no scoped category (every category record is global).
                if cat.scope != Scope::Global {
                    continue;
                }
                if cat.origin == "builtin" {
                    builtin_categories.push(CategoryEntry {
                        name: cat.name.clone(),
                        decl: CategoryDecl {
                            decl_name: cat.decl.clone(),
                            behavior: cat.behavior,
                        },
                        builtin: true,
                    });
                } else {
                    summary_entry(&mut summaries, &graph, &cat.module)
                        .categories
                        .push(SummaryCategory {
                            name: cat.name.clone(),
                            decl: cat.decl.clone(),
                            behavior: cat.behavior,
                            reg_index: cat.reg_index,
                        });
                }
            }
            for constant in layer.consts() {
                summary_entry(&mut summaries, &graph, &constant.module)
                    .consts
                    .push(SummaryConst {
                        name: constant.name.clone(),
                        ty: constant.ty.clone(),
                        meta: super::meta_marks::is_marked_meta(&constant.name),
                    });
            }
            for def in layer.defs() {
                summary_entry(&mut summaries, &graph, &def.module)
                    .defs
                    .push(def.clone());
            }
            for entry in layer.parsers() {
                let scope = match entry.scope {
                    Scope::Global if entry.origin == "builtin" => {
                        builtin_entries.push(Arc::new(EntrySpec::from_record(entry)));
                        continue;
                    }
                    Scope::Global => SummaryScope::Global,
                    Scope::Scoped => SummaryScope::Scoped(entry.ns.clone().unwrap_or_default()),
                    Scope::Local => continue,
                };
                let Some(reg_index) = entry.reg_index else {
                    return Err(FrontendError::Data(format!(
                        "the registration {}:{} of {} has no reg_index",
                        entry.cat, entry.decl, entry.reg_module
                    )));
                };
                summary_entry(&mut summaries, &graph, &entry.reg_module)
                    .parsers
                    .push(SummaryParser {
                        cat: entry.cat.clone(),
                        decl: entry.decl.clone(),
                        kind: entry.kind.clone(),
                        leading: entry.leading,
                        prec: entry.prec,
                        lhs_prec: entry.lhs_prec,
                        prio: entry.prio,
                        origin: entry.origin.clone(),
                        scope,
                        reg_index,
                        decl_module: entry.module.clone(),
                        file: entry.file.clone(),
                        line: entry.line,
                        refs: entry.refs.clone(),
                        tree_form: entry.tree_form.clone(),
                        tree: entry.tree.clone(),
                    });
            }
        }
        for (i, line) in embedded::CORE_NAMESPACES.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let record: NamespacesRecord = serde_json::from_str(line).map_err(|e| {
                FrontendError::Data(format!("core.namespaces.jsonl:{}: {e}", i + 1))
            })?;
            summary_entry(&mut summaries, &graph, &record.module)
                .namespaces
                .extend(record.names);
        }
        // Every module whose data is shipped has a summary, its header at least.
        for module in builtin_positions.keys() {
            summary_entry(&mut summaries, &graph, module);
        }
        let mut modules: HashMap<Name, ModuleData> = HashMap::new();
        let summaries: HashMap<Name, Arc<ModuleSummary>> = summaries
            .into_iter()
            .map(|(module, mut s)| {
                s.parsers.sort_by_key(|p| p.reg_index);
                modules.insert(module.clone(), ModuleData::of_summary(&s));
                (module, Arc::new(s))
            })
            .collect();
        let namespaces =
            Arc::new(core_namespaces().map_err(|e| FrontendError::Data(e.to_string()))?);
        Ok(Toolchain {
            grammar,
            parsers,
            frontend,
            graph,
            builtin_positions,
            builtin_entries,
            builtin_categories,
            modules,
            summaries,
            namespaces,
            decls: OnceLock::new(),
        })
    }

    /// The grammar of the shipped data.
    pub fn grammar(&self) -> &Arc<Grammar> {
        &self.grammar
    }

    /// The parsers of the toolchain's registrations, compiled once each.
    pub fn parsers(&self) -> &Arc<CoreParsers> {
        &self.parsers
    }

    /// The module header parser and the command loop.
    pub fn frontend(&self) -> &EngineFrontend {
        &self.frontend
    }

    /// The import edges of every toolchain module.
    pub fn graph(&self) -> &ToolchainGraph {
        &self.graph
    }

    /// The position of `module` in the toolchain's initialisation order (`core.modules.txt`):
    /// the order of the builtin registrations, whatever a file imports.
    pub fn builtin_position(&self, module: &Name) -> Option<u32> {
        self.builtin_positions.get(module).copied()
    }

    /// The builtin global parser registrations (`origin` `builtin`), in force in every file.
    pub fn builtin_entries(&self) -> &[Arc<EntrySpec>] {
        &self.builtin_entries
    }

    /// The builtin categories, declared in every file.
    pub fn builtin_categories(&self) -> &[CategoryEntry] {
        &self.builtin_categories
    }

    /// What `module` contributes when its data is loaded (`None`: nothing).
    pub fn module_data(&self, module: &Name) -> Option<&ModuleData> {
        self.modules.get(module)
    }

    /// The summary of `module` made from the shipped records, for every module of
    /// `import Lean, Lake` (`None` for the 37 toolchain modules whose data is not shipped); its
    /// declarations are in [`Toolchain::decls`], not in the summary.
    pub fn summary(&self, module: &Name) -> Option<Arc<ModuleSummary>> {
        self.summaries.get(module).cloned()
    }

    /// Whether the crate ships the data of `module`: every module of `import Lean, Lake`
    /// (`core.modules.txt`); the 37 other toolchain modules have their import edges only.
    pub fn has_data_of(&self, module: &Name) -> bool {
        self.builtin_positions.contains_key(module)
    }

    /// The namespaces each module registers (`core.namespaces.jsonl`).
    pub fn namespaces(&self) -> &Arc<ModuleNamespaces> {
        &self.namespaces
    }

    /// The declarations of every module (`core.decls.txt`), read on first use.
    pub fn decls(&self) -> Result<Arc<ModuleDecls>, FrontendError> {
        self.decls
            .get_or_init(|| decls::decode(embedded::CORE_DECLS).map(Arc::new))
            .clone()
    }
}

impl ModuleSource for Toolchain {
    fn toolchain(&self) -> &Toolchain {
        self
    }

    fn import_graph(&self) -> &dyn ImportGraph {
        &self.graph
    }

    fn is_module(&self, module: &Name) -> Option<bool> {
        self.graph.is_module(module)
    }

    fn knows_root(&self, root: &Name) -> bool {
        self.graph
            .modules()
            .iter()
            .any(|t| t.module.get_root() == *root)
    }

    fn module_data(&self, module: &Name) -> Option<&ModuleData> {
        Toolchain::module_data(self, module)
    }

    fn has_data_of(&self, module: &Name) -> bool {
        Toolchain::has_data_of(self, module)
    }

    fn summary(&self, module: &Name) -> Option<Arc<ModuleSummary>> {
        Toolchain::summary(self, module)
    }

    fn namespaces(&self) -> &Arc<ModuleNamespaces> {
        Toolchain::namespaces(self)
    }

    fn decls(&self) -> Result<Arc<ModuleDecls>, FrontendError> {
        Toolchain::decls(self)
    }

    fn parsers(&self) -> &Arc<CoreParsers> {
        Toolchain::parsers(self)
    }
}
