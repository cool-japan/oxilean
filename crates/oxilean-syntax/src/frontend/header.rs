//! **The state after the header** (task 5.0): from the imports a header names to the parser
//! environment Lean's `processHeader` leaves, for headers that import toolchain modules.
//!
//! A port of what `processHeaderCore` (`Lean/Elab/Import.lean:141-175`) and
//! `importModulesCore` (`Lean/Environment.lean:2508-2626`, the module order:
//! [`crate::module::import_modules`]) give the parser, and of `ParserExtension.mkInitial`
//! (`Lean/Parser/Extension.lean:401-407`). The rules (design W11, M3):
//!
//! 1. **Builtin part, always**: the builtin categories, the builtin parser registrations and the
//!    builtin aliases are registered by the `lean` process's initialisation, not by import: they
//!    are in force in every file, a `prelude` file without imports included, ordered by the
//!    position of their module in the toolchain's initialisation order and their `reg_index`.
//! 2. **Imported part**: for every module **with data** in the file's module order
//!    ([`crate::module::ImportedModule::has_data`]): its non-builtin global registrations by
//!    `reg_index` (tier imported), its declared categories, its scoped registrations into the
//!    scoped index, its namespaces, its parser-typed constants, its declarations. The parser
//!    extension exports the same entries at every `.olean` level
//!    (`Lean/ScopedEnvExtension.lean:155-170`, `exportEntry?` unset).
//! 3. **What a non-public import hides**: in a `module` file a module reached only through a
//!    non-public import of a dependency has no data (`needsData` false) and contributes nothing;
//!    in a file that is not a `module` nothing is hidden.
//! 4. **Import failure** (`importModules` throws; `processHeaderCore` catches): the environment
//!    is `mkEmptyEnvironment`, i.e. the builtin part alone, and the error is a message at the
//!    header's start ([`HeaderIssue`]). Two initializers that register the same parser alias
//!    fail the import too ([`HeaderIssue::AliasAlreadyDeclared`]).
//! 5. **Parser aliases of summaries**: in force by the initializer rule ([`super::alias`]).
//!
//! ```
//! use oxilean_syntax::api::CommandParser;
//! use oxilean_syntax::frontend::header::HeaderState;
//! use oxilean_syntax::frontend::imports::HeaderSyntax;
//! use oxilean_syntax::frontend::toolchain::Toolchain;
//! use oxilean_syntax::name::Name;
//! use oxilean_syntax::parser::{InputContext, ParserEnv};
//!
//! let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
//! let input = InputContext::new("prelude\n", "<input>");
//! let header = toolchain.frontend().parse_header(&input);
//! let state = HeaderState::build(&toolchain, &HeaderSyntax::read(&header.syntax), Name::anonymous());
//! assert!(state.issues.is_empty());
//! // A `prelude` file without imports: the ten builtin categories, no module with data.
//! assert_eq!(state.env.category_names().len(), 10);
//! assert_eq!(state.order.with_data().count(), 0);
//! ```

use super::alias::{AliasView, AliasesInForce};
use super::cache::{FiledState, FilingStep, HeaderStateCache};
use super::imported::ImportedCompile;
use super::imports::HeaderSyntax;
use super::layered::ModuleSource;
use super::toolchain::Toolchain;
use super::FrontendError;
use crate::env::decls::{FileDecls, ImportedDecls, ModuleView};
use crate::env::{
    ActiveParser, ConstTable, EntryScope, EntrySpec, EntryTier, NamespaceSet, OrderedState, Placed,
    ScopedIndex, ScopedItem, StateEnv,
};
use crate::module::{import_modules, Import, ImportGraph, ModuleOrder, OLeanLevel};
use crate::name::{Name, NameComponent};
use crate::parser::{Parser, ParserConstError};
use std::collections::HashMap;
use std::sync::Arc;

/// Why `importModules` failed for a header (rule 4); the state is then the builtin part alone.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HeaderIssue {
    /// A module the import closure reaches whose root no toolchain module has: `findOLean`
    /// finds no search path entry with a directory or `.olean` of the root
    /// (`Lean/Util/Path.lean:141-155`, `unknown module prefix …`, followed by the search path).
    UnknownModulePrefix(Name),
    /// A module whose root is a toolchain root but which has no `.olean`: `findOLean` gives a
    /// path, and reading it fails (`Lean/Environment.lean:2482`, `object file … does not exist`).
    MissingObjectFile(Name),
    /// A `module` file imports a module that is not a `module`
    /// (`Lean/Environment.lean:2516-2520`).
    NonModuleImport(Name),
    /// A parser registration of a loaded module could not be compiled (a defect of the shipped
    /// data or of the compiler, never Lean's behaviour).
    ParserNotBuilt(String),
    /// Two initializers of the imported modules that run register the same parser alias (or
    /// one registers a name of the toolchain's builtin aliases): `registerAliasCore` throws
    /// while the imports are initialized (`Lean/Parser/Extension.lean`, lines 187-191), so
    /// `importModules` fails ([`super::alias::AliasesInForce::duplicates`]).
    AliasAlreadyDeclared(Name),
    /// The shipped declarations do not read.
    Data(FrontendError),
}

impl HeaderIssue {
    /// The first line of Lean's message. Lean's text names the file system where it does: the
    /// search path entries after `unknown module prefix` (not given here: the message is its first
    /// line) and the toolchain's directory in `object file …`, written `<sysroot>` here.
    pub fn message(&self) -> String {
        match self {
            HeaderIssue::UnknownModulePrefix(m) => {
                format!("unknown module prefix '{}'", m.get_root())
            }
            HeaderIssue::MissingObjectFile(m) => {
                let path: Vec<String> = m
                    .components()
                    .iter()
                    .map(|c| match c {
                        NameComponent::Str(text) => (*text).to_owned(),
                        NameComponent::Num(n) => n.to_string(),
                    })
                    .collect();
                format!(
                    "object file '<sysroot>/lib/lean/{}.olean' of module {m} does not exist",
                    path.join("/")
                )
            }
            HeaderIssue::NonModuleImport(m) => {
                format!("cannot import non-`module` {m} from `module`")
            }
            HeaderIssue::AliasAlreadyDeclared(a) => {
                format!("alias `{a}` has already been declared")
            }
            HeaderIssue::ParserNotBuilt(e) => format!("parser not built: {e}"),
            HeaderIssue::Data(e) => e.to_string(),
        }
    }
}

/// A planted defect of the header state (the feature `instrument-faults` only): the gates of the
/// header (G-A1, G-A2) must catch each.
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HeaderFault {
    /// Load the data of every module of the order, ignoring `has_data` (rule 3 lost).
    IgnoreHasData,
    /// The builtin part only for a header that imports something (rule 1 lost for a `prelude`
    /// file without imports).
    BuiltinOnlyWithImports,
    /// The builtin registrations in the reverse of the toolchain's initialisation order (rule 1's
    /// order lost; the sets are unchanged).
    BuiltinByFileOrder,
    /// Every import of the file and of every module of the graph read as `public` (rule 3 lost:
    /// in a `module` file nothing reached through a non-public import is hidden).
    AllImportsPublic,
    /// Imported parsers compiled with every alias of the source, not the file's alias table
    /// (`mkLazyImportedParser`'s `s.aliases` lost, module `frontend::imported`).
    ImportedEveryAlias,
    /// FAULT (step S4v, eighth run, finding B-F2): a module the toolchain's import graph knows
    /// is taken as shipped data, also when the crate has no data of it.
    GraphModulesCertain,
}

/// The state after a header: the parser environment, the module order, and what failed.
#[derive(Clone, Debug)]
pub struct HeaderState {
    /// The imports of the header (`HeaderSyntax.imports`).
    pub imports: Vec<Import>,
    /// The header says `module`.
    pub is_module: bool,
    /// The module order with the flags of each module (empty after an import failure).
    pub order: ModuleOrder,
    /// The parser environment after the header.
    pub env: StateEnv,
    /// Why the import failed (rule 4), or a defect while building the state; empty when the
    /// state is Lean's.
    pub issues: Vec<HeaderIssue>,
    /// Modules whose data the header loads but the crate does not ship (the toolchain modules
    /// outside `import Lean, Lake`, such as `Lake.Load.Manifest`: their import edges are shipped,
    /// their parsers, constants, namespaces and declarations are not). Non-empty means the state
    /// lacks what these modules register: not known to be Lean's.
    pub data_not_shipped: Vec<Name>,
    /// The parser aliases of the source's summaries that are in force (the initializer rule,
    /// [`super::alias`]; for the command-line frontend, `Elab.inServer` unset).
    pub aliases: Arc<AliasesInForce>,
}

impl HeaderState {
    /// The state after `header` with the toolchain's modules (see the
    /// [module documentation](self)); `main_module` is `env.mainModule` (private names).
    pub fn build(toolchain: &Toolchain, header: &HeaderSyntax, main_module: Name) -> HeaderState {
        build(toolchain, header, main_module, None, None)
    }

    /// The state after `header` with the modules of `source` (the toolchain, or summaries over
    /// it: [`super::layered::Layered`]); the same rules as [`HeaderState::build`], every module's
    /// contribution read from its summary.
    pub fn build_from(
        source: &dyn ModuleSource,
        header: &HeaderSyntax,
        main_module: Name,
    ) -> HeaderState {
        build(source, header, main_module, None, None)
    }

    /// [`HeaderState::build_from`] with the parser extension's state served by `cache` when a
    /// header with the same filing sequence was built before ([`super::cache`]); the result is
    /// the state [`HeaderState::build_from`] gives.
    pub fn build_cached(
        source: &dyn ModuleSource,
        header: &HeaderSyntax,
        main_module: Name,
        cache: &HeaderStateCache,
    ) -> HeaderState {
        build(source, header, main_module, Some(cache), None)
    }

    /// [`HeaderState::build_cached`] with a planted defect ([`HeaderFault`]).
    #[cfg(feature = "instrument-faults")]
    pub(crate) fn build_cached_with_fault(
        source: &dyn ModuleSource,
        header: &HeaderSyntax,
        main_module: Name,
        cache: &HeaderStateCache,
        fault: Option<HeaderFault>,
    ) -> HeaderState {
        build(source, header, main_module, Some(cache), fault)
    }

    /// [`HeaderState::build`] with a planted defect ([`HeaderFault`]).
    #[cfg(feature = "instrument-faults")]
    pub fn build_with_fault(
        toolchain: &Toolchain,
        header: &HeaderSyntax,
        main_module: Name,
        fault: HeaderFault,
    ) -> HeaderState {
        build(toolchain, header, main_module, None, Some(fault))
    }

    /// [`HeaderState::build_from`] with a planted defect ([`HeaderFault`]).
    #[cfg(feature = "instrument-faults")]
    pub fn build_from_with_fault(
        source: &dyn ModuleSource,
        header: &HeaderSyntax,
        main_module: Name,
        fault: HeaderFault,
    ) -> HeaderState {
        build(source, header, main_module, None, Some(fault))
    }
}

#[cfg(feature = "instrument-faults")]
type Fault = Option<HeaderFault>;
#[cfg(not(feature = "instrument-faults"))]
type Fault = Option<std::convert::Infallible>;

#[cfg(feature = "instrument-faults")]
fn has_fault(fault: Fault, which: HeaderFault) -> bool {
    fault == Some(which)
}

/// The failure of `importModules` for `order` (rule 4): the first module of the order the source
/// does not know (Lean reads the `.olean`s in this order and throws at the first it cannot find),
/// then, for a `module` file, the first direct import that is not a `module`.
fn import_failure(
    source: &dyn ModuleSource,
    imports: &[Import],
    is_module: bool,
    order: &ModuleOrder,
) -> Option<HeaderIssue> {
    if let Some(m) = order
        .modules()
        .iter()
        .find(|m| order.missing().contains(&m.module))
    {
        let known_root = source.knows_root(&m.module.get_root());
        return Some(if known_root {
            HeaderIssue::MissingObjectFile(m.module.clone())
        } else {
            HeaderIssue::UnknownModulePrefix(m.module.clone())
        });
    }
    if is_module {
        for i in imports {
            if source.is_module(&i.module) == Some(false) {
                return Some(HeaderIssue::NonModuleImport(i.module.clone()));
            }
        }
    }
    None
}

/// The import graph of a source with every import read as `public` (the planted fault
/// [`HeaderFault::AllImportsPublic`]).
#[cfg(feature = "instrument-faults")]
struct AllPublic<'a> {
    source: &'a dyn ImportGraph,
    cache: std::sync::Mutex<HashMap<Name, Arc<[Import]>>>,
}

#[cfg(feature = "instrument-faults")]
impl AllPublic<'_> {
    fn imports(&self, module: &Name) -> Option<Arc<[Import]>> {
        let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(hit) = cache.get(module) {
            return Some(hit.clone());
        }
        let list: Arc<[Import]> = self
            .source
            .imports_of(module)?
            .iter()
            .map(|i| Import {
                is_exported: true,
                ..i.clone()
            })
            .collect();
        cache.insert(module.clone(), list.clone());
        Some(list)
    }
}

/// The order of `imports` over `graph` (with the planted fault, over every import made public).
fn module_order(
    graph: &dyn ImportGraph,
    imports: &[Import],
    is_module: bool,
    fault: Fault,
) -> ModuleOrder {
    let _ = &fault;
    #[cfg(feature = "instrument-faults")]
    if has_fault(fault, HeaderFault::AllImportsPublic) {
        let public = AllPublic {
            source: graph,
            cache: std::sync::Mutex::new(HashMap::new()),
        };
        let mut all: HashMap<Name, Vec<Import>> = HashMap::new();
        let mut stack: Vec<Name> = imports.iter().map(|i| i.module.clone()).collect();
        while let Some(m) = stack.pop() {
            if all.contains_key(&m) {
                continue;
            }
            if let Some(list) = public.imports(&m) {
                stack.extend(list.iter().map(|i| i.module.clone()));
                all.insert(m, list.to_vec());
            }
        }
        let file_imports: Vec<Import> = imports
            .iter()
            .map(|i| Import {
                is_exported: true,
                ..i.clone()
            })
            .collect();
        return import_modules(&all, &file_imports, OLeanLevel::of_header(is_module));
    }
    import_modules(graph, imports, OLeanLevel::of_header(is_module))
}

/// Files `steps` into a new state: categories declared, registrations filed with the parser
/// `source` compiles for each (a key filed twice keeps its first filing, the state model).
fn file_steps(
    source: &dyn ModuleSource,
    steps: &[FilingStep],
    imported: Option<&ImportedCompile>,
) -> FiledState {
    let mut state = OrderedState::new();
    let mut failures = Vec::new();
    for step in steps {
        match step {
            FilingStep::Category(name, decl) => state.add_category(name.clone(), decl.clone()),
            FilingStep::Entry(tier, spec) => match imported_entry(source, spec, imported) {
                Ok(parser) => {
                    let _ = state.insert(
                        *tier,
                        ActiveParser {
                            cat: spec.cat.clone(),
                            decl: spec.decl.clone(),
                            leading: spec.leading,
                            prio: spec.prio,
                            parser,
                        },
                    );
                }
                Err(e) => failures.push(e),
            },
        }
    }
    FiledState { state, failures }
}

/// The parser of an imported registration: the source's compilation, or the file's
/// ([`ImportedCompile::entry_parser`]).
fn imported_entry(
    source: &dyn ModuleSource,
    spec: &EntrySpec,
    imported: Option<&ImportedCompile>,
) -> Result<Parser, String> {
    let shared = || {
        source
            .parsers()
            .parser(&spec.cat, &spec.decl)
            .map_err(|message| ParserConstError::Failed {
                decl_name: spec.decl.clone(),
                message,
            })
    };
    let result = match imported {
        Some(i) => i.entry_parser(spec, &shared),
        None => shared(),
    };
    result.map_err(|e| match e {
        ParserConstError::Failed { message, .. } => message,
        other => other.to_string(),
    })
}

fn build(
    source: &dyn ModuleSource,
    header: &HeaderSyntax,
    main_module: Name,
    cache: Option<&HeaderStateCache>,
    fault: Fault,
) -> HeaderState {
    let _ = &fault;
    let toolchain = source.toolchain();
    let imports = header.imports();
    let is_module = header.is_module;
    let order = module_order(source.import_graph(), &imports, is_module, fault);
    let mut issues = Vec::new();
    let mut failed = import_failure(source, &imports, is_module, &order);
    let mut aliases = AliasesInForce::default();
    if failed.is_none() {
        aliases = AliasesInForce::of_order(source, &order, false);
        if let Some((alias, _)) = aliases.duplicates.first() {
            failed = Some(HeaderIssue::AliasAlreadyDeclared(alias.clone()));
        }
    }
    let order = match failed {
        Some(issue) => {
            issues.push(issue);
            let order = ModuleOrder::default();
            aliases = AliasesInForce::of_order(source, &order, false);
            order
        }
        None => order,
    };
    // The modules whose data is loaded, with their position in the file's order.
    let mut with_data: Vec<(u32, &Name)> = Vec::new();
    for (i, m) in order.modules().iter().enumerate() {
        #[cfg(feature = "instrument-faults")]
        let loaded = m.has_data || has_fault(fault, HeaderFault::IgnoreHasData);
        #[cfg(not(feature = "instrument-faults"))]
        let loaded = m.has_data;
        if loaded {
            with_data.push((u32::try_from(i).unwrap_or(u32::MAX), &m.module));
        }
    }
    let file_position: HashMap<&Name, u32> = with_data.iter().map(|(i, m)| (*m, *i)).collect();
    let mut scoped = ScopedIndex::new();
    let mut consts = ConstTable::new();
    // The filing sequence of the parser extension's state (rules 1 and 2).
    let mut steps: Vec<FilingStep> = Vec::new();
    // Rule 1: the builtin part.
    #[cfg(feature = "instrument-faults")]
    let builtin_part =
        !(has_fault(fault, HeaderFault::BuiltinOnlyWithImports) && imports.is_empty());
    #[cfg(not(feature = "instrument-faults"))]
    let builtin_part = true;
    if builtin_part {
        for cat in toolchain.builtin_categories() {
            steps.push(FilingStep::Category(cat.name.clone(), cat.decl.clone()));
        }
        for spec in toolchain.builtin_entries() {
            #[cfg(feature = "instrument-faults")]
            let position = if has_fault(fault, HeaderFault::BuiltinByFileOrder) {
                toolchain
                    .builtin_position(&spec.reg_module)
                    .map(|p| u32::MAX - p)
            } else {
                toolchain.builtin_position(&spec.reg_module)
            };
            #[cfg(not(feature = "instrument-faults"))]
            let position = toolchain.builtin_position(&spec.reg_module);
            let Some(module) = position else { continue };
            let tier = EntryTier::Builtin {
                module,
                reg_index: spec.reg_index.unwrap_or(0),
            };
            steps.push(FilingStep::Entry(tier, spec.clone()));
        }
    }
    // Rule 2: the modules with data, in the file's order.
    let mut data_not_shipped = Vec::new();
    for (position, module) in &with_data {
        if !source.has_data_of(module) {
            data_not_shipped.push((*module).clone());
        }
        let Some(data) = source.module_data(module) else {
            continue;
        };
        for cat in &data.categories {
            steps.push(FilingStep::Category(cat.name.clone(), cat.decl.clone()));
        }
        for spec in &data.global {
            let tier = EntryTier::Imported {
                module: *position,
                reg_index: spec.reg_index.unwrap_or(0),
            };
            steps.push(FilingStep::Entry(tier, spec.clone()));
        }
        for spec in &data.scoped {
            if let EntryScope::Scoped(ns) = &spec.scope {
                scoped.add_imported(
                    ns.clone(),
                    Placed {
                        item: ScopedItem::Parser(spec.clone()),
                        module: *position,
                        index: spec.reg_index.unwrap_or(0),
                    },
                );
            }
        }
        for (name, info) in &data.consts {
            consts.insert(name.clone(), info.clone());
        }
    }
    // `mkLazyImportedParser` with the file's alias table: when an alias of the source differs
    // in the file, the filed state depends on the table, so the cache (keyed by the filing
    // sequence) is not used.
    #[cfg(feature = "instrument-faults")]
    let every_alias = has_fault(fault, HeaderFault::ImportedEveryAlias);
    #[cfg(not(feature = "instrument-faults"))]
    let every_alias = false;
    let imported = if every_alias {
        None
    } else {
        ImportedCompile::new(source.parsers().grammar(), &Arc::new(aliases.clone())).map(Arc::new)
    };
    let filed = match (cache, &imported) {
        (Some(cache), None) => cache.serve(&steps, &|| file_steps(source, &steps, None)),
        (_, imported) => file_steps(source, &steps, imported.as_deref()),
    };
    issues.extend(filed.failures.into_iter().map(HeaderIssue::ParserNotBuilt));
    let state = filed.state;
    let namespaces = source.namespaces().clone();
    let loaded = namespaces.loaded_mask(&|m: &Name| file_position.contains_key(m));
    let import_all: Vec<Name> = order
        .modules()
        .iter()
        .filter(|m| m.import_all)
        .map(|m| m.module.clone())
        .collect();
    let decls = match source.decls() {
        Ok(index) => {
            let view = |m: &Name| match order.get(m) {
                Some(i) if file_position.contains_key(m) && *m != main_module => {
                    if !is_module || i.import_all {
                        ModuleView::All
                    } else {
                        ModuleView::Exported
                    }
                }
                _ => ModuleView::Hidden,
            };
            // Step S4t (`env::generated`): the declaration set of a module whose data the crate
            // does not ship is a lower bound of Lean's; a shipped one is the dump's, complete.
            // Eighth run of S4v (finding B-F2 of the check of the seventh): the question is
            // whether the toolchain has the module's DATA (`Toolchain::has_data_of`), not
            // whether its import graph knows the module: the graph also has the modules outside
            // the shipped closure, and a summary a caller layers for one of them was read from
            // its text like any other (`Layered::new`).
            let toolchain = source.toolchain();
            #[cfg(feature = "instrument-faults")]
            let by_graph = has_fault(fault, HeaderFault::GraphModulesCertain);
            #[cfg(not(feature = "instrument-faults"))]
            let by_graph = false;
            let lower_bound: Vec<bool> = index
                .modules()
                .iter()
                .map(|m| {
                    if by_graph {
                        toolchain.graph().get(m).is_none()
                    } else {
                        !source.is_toolchain_module(m)
                    }
                })
                .collect();
            // Rule (b) for the imports: the namespaces their summaries record (a module of the
            // closure outside the toolchain without the record: every namespace).
            let mut imported_inst = Some(std::collections::BTreeSet::new());
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                match source
                    .summary(m)
                    .and_then(|s| s.instance_namespaces.clone())
                {
                    Some(nss) => {
                        if let Some(set) = imported_inst.as_mut() {
                            set.extend(nss);
                        }
                    }
                    None => imported_inst = None,
                }
            }
            // Rule (a)'s narrowing for the imports: their written auxiliary names (a module of
            // the closure outside the toolchain without the record: every component).
            let mut imported_aux = Some(std::collections::BTreeSet::new());
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                match source.summary(m).and_then(|s| s.aux_names.clone()) {
                    Some(names) => {
                        if let Some(set) = imported_aux.as_mut() {
                            set.extend(names);
                        }
                    }
                    None => imported_aux = None,
                }
            }
            let mut imported_extending = Some(std::collections::BTreeSet::new());
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                match source.summary(m).and_then(|s| s.extending.clone()) {
                    Some(names) => {
                        if let Some(set) = imported_extending.as_mut() {
                            set.extend(names);
                        }
                    }
                    None => imported_extending = None,
                }
            }
            let mut imported_rewritten = Some(std::collections::BTreeSet::new());
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                match source.summary(m).and_then(|s| s.rewritten.clone()) {
                    Some(names) => {
                        if let Some(set) = imported_rewritten.as_mut() {
                            set.extend(names);
                        }
                    }
                    None => imported_rewritten = None,
                }
            }
            let mut imported_variable_let_recs = Some(std::collections::BTreeSet::new());
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                match source.summary(m).and_then(|s| s.variable_let_recs.clone()) {
                    Some(names) => {
                        if let Some(set) = imported_variable_let_recs.as_mut() {
                            set.extend(names);
                        }
                    }
                    None => imported_variable_let_recs = None,
                }
            }
            let mut imported_stored = Some(crate::env::generated::StoredTactic::None);
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                let stored = source.summary(m).and_then(|s| s.stored_tactics);
                imported_stored = imported_stored.zip(stored).map(|(a, b)| a.max(b));
            }
            let mut imported_touched = Some(std::collections::BTreeSet::new());
            let mut imported_patterns = Vec::new();
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                if let Some(s) = source.summary(m) {
                    imported_patterns.extend(s.touched_patterns.iter().cloned());
                }
                match source.summary(m).and_then(|s| s.touched.clone()) {
                    Some(names) => {
                        if let Some(set) = imported_touched.as_mut() {
                            set.extend(names);
                        }
                    }
                    None => imported_touched = None,
                }
            }
            // Step S4v, entry 4: the structures without parents of the imports and the
            // conditional members of their closed lists (a module without the record: none
            // known, the wide side).
            let mut imported_parentless = Some((
                std::collections::BTreeSet::new(),
                std::collections::BTreeSet::new(),
            ));
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                let summary = source.summary(m);
                let record = summary
                    .as_ref()
                    .and_then(|s| Some((s.parentless.clone()?, s.parentless_extra.clone()?)));
                match record {
                    Some((names, extra)) => {
                        if let Some((set, extra_set)) = imported_parentless.as_mut() {
                            set.extend(names);
                            extra_set.extend(extra);
                        }
                    }
                    None => imported_parentless = None,
                }
            }
            // Third run of S4v, item 1: the kinds of the imports' declared constants (a module
            // without the record: none known, the wide side; one name with two kinds: not
            // known).
            let mut imported_kinds = Some(std::collections::BTreeMap::new());
            let mut kind_conflicts = Vec::new();
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                match source.summary(m).and_then(|s| s.decl_kinds.clone()) {
                    Some(entries) => {
                        if let Some(map) = imported_kinds.as_mut() {
                            for (name, kind) in entries {
                                if map.insert(name.clone(), kind).is_some_and(|k| k != kind) {
                                    kind_conflicts.push(name);
                                }
                            }
                        }
                    }
                    None => imported_kinds = None,
                }
            }
            if let Some(map) = imported_kinds.as_mut() {
                for name in &kind_conflicts {
                    map.remove(name);
                }
            }
            // Third run of S4v, item 2: the structure records of the imports (a module
            // without the record: none known, the wide side; one name with two different
            // records: not known).
            let mut imported_structs = Some(std::collections::BTreeMap::new());
            let mut struct_conflicts = Vec::new();
            for (m, lower) in index.modules().iter().zip(&lower_bound) {
                if !*lower || !file_position.contains_key(m) {
                    continue;
                }
                match source.summary(m).and_then(|s| s.decl_structs.clone()) {
                    Some(entries) => {
                        if let Some(map) = imported_structs.as_mut() {
                            for (name, record) in entries {
                                if map
                                    .insert(name.clone(), record.clone())
                                    .is_some_and(|r| r != record)
                                {
                                    struct_conflicts.push(name);
                                }
                            }
                        }
                    }
                    None => imported_structs = None,
                }
            }
            if let Some(map) = imported_structs.as_mut() {
                for name in &struct_conflicts {
                    map.remove(name);
                }
            }
            // Seventh run of S4v: a name two loaded modules declare, one of them read from its
            // text: Lean refused one of the declarations, so neither the kind nor the record
            // a summary gives is known to be Lean's (`ModuleDecls::contested_names`).
            let loaded_module = |m: u32| {
                index
                    .modules()
                    .get(m as usize)
                    .is_some_and(|n| file_position.contains_key(n))
            };
            let text_module = |m: u32| lower_bound.get(m as usize).copied().unwrap_or(true);
            for name in index.contested_names(&loaded_module, &text_module) {
                if let Some(map) = imported_kinds.as_mut() {
                    map.remove(&name);
                }
                if let Some(map) = imported_structs.as_mut() {
                    map.remove(&name);
                }
            }
            Some(FileDecls {
                imported: ImportedDecls::new(index, &view),
                main_module: main_module.clone(),
                import_all: Arc::from(import_all.clone()),
                is_module,
                generated: Some(
                    crate::env::generated::GeneratedDoubt::new(lower_bound, imported_inst)
                        .with_imported_aux(imported_aux)
                        .with_imported_extending(imported_extending)
                        .with_imported_touched(imported_touched)
                        .with_imported_touched_patterns(imported_patterns)
                        .with_imported_parentless(imported_parentless)
                        .with_imported_kinds(imported_kinds)
                        .with_imported_structs(imported_structs)
                        .with_imported_rewritten(imported_rewritten)
                        .with_imported_variable_let_recs(imported_variable_let_recs)
                        .with_imported_stored_tactics(imported_stored),
                ),
                ..FileDecls::default()
            })
        }
        Err(e) => {
            issues.push(HeaderIssue::Data(e));
            None
        }
    };
    let aliases = Arc::new(aliases);
    let builder: Arc<dyn crate::env::ParserBuilder> = if aliases.is_empty() {
        source.parsers().clone()
    } else {
        Arc::new(AliasView {
            base: source.parsers().clone(),
            aliases: aliases.clone(),
            imported,
        })
    };
    let mut env = StateEnv::new(
        state,
        Arc::new(scoped),
        NamespaceSet::from_modules(namespaces, loaded),
        Arc::new(consts),
        main_module,
        builder,
    );
    env.import_all_modules = Arc::from(import_all);
    env.decls = decls;
    HeaderState {
        imports,
        is_module,
        order,
        env,
        issues,
        data_not_shipped,
        aliases,
    }
}
