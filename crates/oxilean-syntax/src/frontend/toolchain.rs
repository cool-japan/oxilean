//! **The toolchain as a source of modules**: the shipped data of `data/` grouped by module, so
//! that the state after a header can be built from the modules the header loads
//! ([`super::header::HeaderState::build`]).
//!
//! Per module (the module that registers each record): the parser registrations (`reg_module`;
//! the builtin ones apart, they are in force in every file), the declared categories (`module`;
//! the builtin ones apart), the parser-typed constants (`module`), the namespaces
//! (`core.namespaces.jsonl`), the declarations (`core.decls.txt`, [`super::decls`]) and the
//! import edges (`core.imports.jsonl`, [`super::imports`]). The parsers are compiled on demand and
//! once each, by the same [`CoreParsers`] as [`crate::engine::core_env::core_engine`].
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
use super::FrontendError;
use crate::engine::core_env::{core_namespaces, CoreParsers};
use crate::engine::EngineFrontend;
use crate::env::{
    CategoryDecl, EntryScope, EntrySpec, ModuleDecls, ModuleNamespaces, ParserConstInfo,
};
use crate::grammar::{embedded, Grammar, Scope};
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

/// What one module contributes when its data is loaded.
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
        let mut modules: HashMap<Name, ModuleData> = HashMap::new();
        for layer in grammar.layers() {
            for cat in layer.categories() {
                // The toolchain declares no scoped category (every category record is global).
                if cat.scope != Scope::Global {
                    continue;
                }
                let entry = CategoryEntry {
                    name: cat.name.clone(),
                    decl: CategoryDecl {
                        decl_name: cat.decl.clone(),
                        behavior: cat.behavior,
                    },
                    builtin: cat.origin == "builtin",
                };
                if entry.builtin {
                    builtin_categories.push(entry);
                } else {
                    modules
                        .entry(cat.module.clone())
                        .or_default()
                        .categories
                        .push(entry);
                }
            }
            for constant in layer.consts() {
                modules
                    .entry(constant.module.clone())
                    .or_default()
                    .consts
                    .push((
                        constant.name.clone(),
                        ParserConstInfo {
                            module: Some(constant.module.clone()),
                            is_descr: constant.is_descr(),
                            leading: constant.is_leading(),
                        },
                    ));
            }
            for entry in layer.parsers() {
                let spec = Arc::new(EntrySpec::from_record(entry));
                match &spec.scope {
                    EntryScope::Global if spec.builtin => builtin_entries.push(spec),
                    EntryScope::Global => modules
                        .entry(spec.reg_module.clone())
                        .or_default()
                        .global
                        .push(spec),
                    EntryScope::Scoped(_) => modules
                        .entry(spec.reg_module.clone())
                        .or_default()
                        .scoped
                        .push(spec),
                    EntryScope::Local => {}
                }
            }
        }
        for data in modules.values_mut() {
            data.global.sort_by_key(|s| s.reg_index);
            data.scoped.sort_by_key(|s| s.reg_index);
        }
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
