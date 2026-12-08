//! **The environment of a `grammar=mathlib` case** (the merge of the native family `script`,
//! W10, 2026-12-08; the shared edit request of step P1).
//!
//! Real Lean answers a case of a Mathlib family in the environment of the family's program:
//! `import Lean` and the family's modules ([`super::lean::imports`]; `script`: `import Lean`,
//! `import Mathlib.Util.Superscript`). A case whose parser reaches a category (the author's
//! `categoryParser `term 0` on `x ᵃ`, an outer `termParser` on a superscript) sees the entries
//! those modules register: Mathlib's `superscriptTerm` / `subscriptTerm`
//! (`Mathlib/Util/Superscript.lean:264`, `:300`, `@[term_parser]`). Until this merge the harness
//! ran every case in the toolchain environment (N5.2 point 4 assumed no case reaches a category
//! with Mathlib entries; the script author's cases do).
//!
//! The environment is built as the engine's own toolchain environment is
//! ([`oxilean_syntax::engine::core_env::core_engine`]), over the toolchain and Mathlib layers of
//! `OXILEAN_GRAMMAR_ROOT`, with the module order of the program's header:
//!
//! * the header's imports are `HeaderSyntax.imports` of a non-`module` file
//!   ([`header_imports`]: `Init` first, every import exported), the order is Lean's
//!   `importModules` over the module graph of `OXILEAN_MODORDER_ROOT`
//!   (`allroots.graph.txt`, the graph the corpus pass reads; [`import_modules`]);
//! * a global entry is placed at its import tier by the positions of that order and left out
//!   when its module is not imported ([`oxilean_syntax::env::EntrySpec::import_tier`]), a
//!   scoped entry is indexed only when its module is imported, a category exists only when the
//!   module that declares it is imported;
//! * the parser-typed constants of both layers are known (as in the corpus driver's views);
//! * the namespaces are the toolchain's (`core.namespaces.jsonl`): the cases open no Mathlib
//!   namespace.
//!
//! A `grammar=mathlib` case of a family without its program (the harness's own test families)
//! keeps the toolchain environment.

use super::lean::imports;
use oxilean_syntax::engine::core_env::{core_namespaces, CoreParsers};
use oxilean_syntax::env::{
    ActiveParser, CategoryDecl, ConstTable, EntryScope, EntrySpec, NamespaceSet, OrderedState,
    ParserConstInfo, Placed, ScopedIndex, ScopedItem, StateEnv,
};
use oxilean_syntax::grammar::{Grammar, Scope};
use oxilean_syntax::module::{header_imports, import_modules, Import, ImportLine, OLeanLevel};
use oxilean_syntax::name::Name;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The variable naming the directory of Lean's module graph (`allroots.graph.txt`).
pub const ENV_MODORDER_ROOT: &str = "OXILEAN_MODORDER_ROOT";

/// The message of a `grammar=mathlib` case of a Mathlib family without the module graph.
pub const SKIP_NO_MODORDER_ROOT: &str = "skipped: OXILEAN_MODORDER_ROOT is not set (a \
     grammar=mathlib case runs in the environment of its family's program, whose module order \
     needs Lean's module graph)";

fn flag(s: &str) -> bool {
    s == "1"
}

/// Reads `allroots.graph.txt`: per module, the imports its `.olean` records
/// (`G <module> is_module=<b> <import>:<all>:<exported>:<meta> …`; the format the corpus
/// driver reads, `tests/gold/mod.rs`, `read_module_graph`).
pub fn read_module_graph(text: &str) -> Result<ModuleGraph, String> {
    let mut graph = HashMap::new();
    for line in text.lines().filter(|l| l.starts_with("G ")) {
        let mut words = line[2..].split(' ').filter(|w| !w.is_empty());
        let module = words
            .next()
            .ok_or_else(|| format!("no module in {line:?}"))
            .and_then(|m| Name::from_display(m).map_err(|e| format!("{m}: {e:?}")))?;
        let mut list = Vec::new();
        for w in words.filter(|w| !w.starts_with("is_module=")) {
            let parts: Vec<&str> = w.rsplitn(4, ':').collect();
            let [is_meta, is_exported, import_all, name] = parts.as_slice() else {
                return Err(format!("bad import {w:?} in {line:?}"));
            };
            list.push(Import {
                module: Name::from_display(name).map_err(|e| format!("{name}: {e:?}"))?,
                import_all: flag(import_all),
                is_exported: flag(is_exported),
                is_meta: flag(is_meta),
            });
        }
        graph.insert(module, list);
    }
    Ok(graph)
}

/// Lean's module graph: per module, its imports.
type ModuleGraph = HashMap<Name, Vec<Import>>;

/// The module graph of `OXILEAN_MODORDER_ROOT` (read once per test process); `Ok(None)`
/// without the variable.
fn graph() -> Result<Option<&'static ModuleGraph>, String> {
    static GRAPH: OnceLock<Result<Option<ModuleGraph>, String>> = OnceLock::new();
    GRAPH
        .get_or_init(|| {
            let Some(root) = std::env::var_os(ENV_MODORDER_ROOT) else {
                return Ok(None);
            };
            let path = std::path::PathBuf::from(root).join("allroots.graph.txt");
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            read_module_graph(&text).map(Some)
        })
        .as_ref()
        .map(Option::as_ref)
        .map_err(Clone::clone)
}

/// Whether `family` has a program of its own with modules besides `Lean` (a Mathlib family).
pub fn has_program(family: &str) -> bool {
    imports(family).is_ok_and(|m| m.len() > 1)
}

/// The environment of `family`'s program over `grammar` (the toolchain and Mathlib layers),
/// built once per family and test process. `Err` names why it cannot be built (the message of a
/// skip when the module graph is not given).
pub fn program_env(family: &str, grammar: &Arc<Grammar>) -> Result<Arc<StateEnv>, String> {
    type Envs = Mutex<HashMap<String, Result<Arc<StateEnv>, String>>>;
    static ENVS: OnceLock<Envs> = OnceLock::new();
    let envs = ENVS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut envs = envs.lock().map_err(|e| format!("the environments: {e}"))?;
    envs.entry(family.to_owned())
        .or_insert_with(|| build(family, grammar).map(Arc::new))
        .clone()
}

fn build(family: &str, grammar: &Arc<Grammar>) -> Result<StateEnv, String> {
    let graph = graph()?.ok_or_else(|| SKIP_NO_MODORDER_ROOT.to_owned())?;
    let lines: Vec<ImportLine> = imports(family)?
        .iter()
        .map(|m| {
            Ok(ImportLine {
                module: Name::from_display(m).map_err(|e| format!("{m}: {e:?}"))?,
                public: false,
                meta: false,
                all: false,
            })
        })
        .collect::<Result<_, String>>()?;
    let order = import_modules(
        graph,
        &header_imports(false, false, &lines),
        OLeanLevel::of_header(false),
    );
    if !order.missing().is_empty() {
        return Err(format!(
            "the module graph does not know {:?} (imports of the family {family})",
            order.missing()
        ));
    }
    let positions: HashMap<Name, u32> = order
        .modules()
        .iter()
        .enumerate()
        .filter_map(|(i, m)| Some((m.module.clone(), u32::try_from(i).ok()?)))
        .collect();
    let position = |m: &Name| positions.get(m).copied();
    let parsers = Arc::new(CoreParsers::new(grammar.clone()));
    let mut state = OrderedState::new();
    let mut scoped = ScopedIndex::new();
    let mut consts = ConstTable::new();
    for layer in grammar.layers() {
        for cat in layer.categories() {
            if cat.scope == Scope::Global && position(&cat.module).is_some() {
                state.add_category(
                    cat.name.clone(),
                    CategoryDecl {
                        decl_name: cat.decl.clone(),
                        behavior: cat.behavior,
                    },
                );
            }
        }
        for constant in layer.consts() {
            consts.insert(
                constant.name.clone(),
                ParserConstInfo {
                    module: Some(constant.module.clone()),
                    is_descr: constant.is_descr(),
                    leading: constant.is_leading(),
                },
            );
        }
    }
    for layer in grammar.layers() {
        for entry in layer.parsers() {
            let spec = EntrySpec::from_record(entry);
            match &spec.scope {
                EntryScope::Global => {
                    let Some(tier) = spec.import_tier(&position, &position) else {
                        continue;
                    };
                    let parser = parsers
                        .parser(&spec.cat, &spec.decl)
                        .map_err(|e| format!("{} ({}): {e}", spec.decl, family))?;
                    let active = ActiveParser {
                        cat: spec.cat.clone(),
                        decl: spec.decl.clone(),
                        leading: spec.leading,
                        prio: spec.prio,
                        parser,
                    };
                    // A key registered twice keeps its first registration (the state model).
                    let _ = state.insert(tier, active);
                }
                EntryScope::Scoped(ns) => {
                    let Some(module) = position(&spec.reg_module) else {
                        continue;
                    };
                    scoped.add_imported(
                        ns.clone(),
                        Placed {
                            item: ScopedItem::Parser(Arc::new(spec.clone())),
                            module,
                            index: spec.reg_index.unwrap_or(0),
                        },
                    );
                }
                EntryScope::Local => {}
            }
        }
    }
    let namespaces = core_namespaces().map_err(|e| e.to_string())?;
    let loaded: Arc<[bool]> = Arc::from(vec![true; namespaces.modules().len()]);
    Ok(StateEnv::new(
        state,
        Arc::new(scoped),
        NamespaceSet::from_modules(Arc::new(namespaces), loaded),
        Arc::new(consts),
        Name::anonymous(),
        parsers,
    ))
}
