//! **The parser of the shipped toolchain grammar** (phase 3b): the environment after
//! `import Lean, Lake` built from [`crate::grammar::embedded`] with the engine algebra, and the
//! frontend over it. No file access: everything comes from the data compiled into the crate.
//!
//! * [`CoreParsers`] is the [`ParserBuilder`]: one [`Compiler`] with [`EngineAlgebra`] over the
//!   toolchain layer, the parser of each registration compiled once from its record, the
//!   aliases evaluated from their values.
//! * [`core_engine`] puts every global registration into an [`OrderedState`] at its import time
//!   (builtin registrations by the position of their module in the toolchain's module order and
//!   their `reg_index`, the others as imported in the same order), every scoped registration
//!   into the [`ScopedIndex`], the namespaces and the parser-typed constants into the view, and
//!   returns the [`StateEnv`] with the [`EngineFrontend`].
//!
//! ```
//! use oxilean_syntax::api::CommandParser;
//! use oxilean_syntax::engine::core_env::core_engine;
//! use oxilean_syntax::parser::{InputContext, ParserModuleContext};
//! use std::sync::Arc;
//!
//! let engine = core_engine().expect("the shipped grammar builds");
//! let input = InputContext::new("#check 1 + 1\n", "<input>");
//! let context = ParserModuleContext::new(Arc::new(engine.env.clone()));
//! let header = engine.frontend.parse_header(&input);
//! let command = engine.frontend.parse_command(&input, &context, &header.state);
//! assert!(command.gap.is_none() && command.messages.is_empty());
//! assert!(command.syntax.is_of_kind(&oxilean_syntax::name::Name::dotted("Lean.Parser.Command.check")));
//! ```

use super::frontend::EngineFrontend;
use super::gaps::not_implemented_fn;
use super::quotation::registration_parser;
use super::toolchain::{ToolchainApp, ToolchainParsers};
use super::EngineAlgebra;
use crate::env::{
    ActiveParser, CategoryDecl, ConstTable, EntryScope, EntrySpec, ModuleNamespaces, NamespaceSet,
    OrderedState, ParserBuilder, ParserConstInfo, Placed, ScopedIndex, ScopedItem, StateEnv,
};
use crate::grammar::{
    embedded, AliasRecord, CompileError, Compiler, Grammar, GrammarCompiler, RecordError, Scope,
    Value,
};
use crate::name::Name;
use crate::parser::{
    AliasEntry, AliasValue, Parser, ParserConst, ParserConstError, ParserFn, ParserInfo,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

/// The compiler of a grammar with the engine algebra.
pub type EngineCompiler = Compiler<EngineAlgebra, Arc<Grammar>>;

/// The parsers of a grammar for an environment view: compiled once each.
pub struct CoreParsers {
    grammar: Arc<Grammar>,
    compiler: EngineCompiler,
    cache: Mutex<HashMap<(Name, Name), Result<Parser, String>>>,
    aliases: HashMap<Name, AliasEntry<Parser>>,
    /// The aliases whose value does not evaluate (left out of the view).
    pub alias_failures: Vec<String>,
    toolchain: ToolchainParsers,
}

/// Applies the function value of an alias to parsers. A failure is a defect of the data or of
/// the compiler; the alias then answers a parser that records it as not implemented under the
/// alias's name (the signature of an alias has no error).
fn apply_alias(alias: &Name, f: &Value<Parser>, args: &[&Parser]) -> Parser {
    let values: Vec<Value<Parser>> = args.iter().map(|p| Value::Parser((*p).clone())).collect();
    let applied = match f {
        Value::Fn(func) => func(&values).and_then(Value::into_parser),
        other => Err(CompileError::TypeMismatch {
            expected: "function",
            found: other.kind_name(),
        }),
    };
    applied
        .unwrap_or_else(|_| Parser::new(ParserInfo::default(), not_implemented_fn(alias.clone())))
}

/// The alias entry of an `alias` record, its value evaluated by `compiler`.
pub fn compile_alias(
    compiler: &EngineCompiler,
    r: &AliasRecord,
) -> Result<AliasEntry<Parser>, String> {
    let name = r.alias.clone();
    let tree = r
        .value
        .as_ref()
        .ok_or_else(|| format!("alias {name}: no value"))?;
    let value = compiler
        .eval_expr(tree, &[])
        .map_err(|e| format!("alias {name}: {e}"))?;
    let value = match (r.arity, value) {
        (0, Value::Parser(p)) => AliasValue::Const(p),
        (1, f @ Value::Fn(_)) => {
            AliasValue::Unary(Arc::new(move |p: &Parser| apply_alias(&name, &f, &[p])))
        }
        (2, f @ Value::Fn(_)) => AliasValue::Binary(Arc::new(move |p: &Parser, q: &Parser| {
            apply_alias(&name, &f, &[p, q])
        })),
        (arity, other) => {
            return Err(format!(
                "alias {}: arity {arity}, value a {}",
                r.alias,
                other.kind_name()
            ))
        }
    };
    Ok(AliasEntry {
        value,
        decl_name: r.decl.clone(),
        kind: r.kind.clone(),
        stack_sz: r.stack_size.and_then(|n| usize::try_from(n).ok()),
        auto_group_args: r.auto_group_args,
    })
}

impl CoreParsers {
    /// The parsers of `grammar`: its compiler and its aliases (every alias record of every
    /// layer, the higher layer's when two have the same alias).
    pub fn new(grammar: Arc<Grammar>) -> CoreParsers {
        let compiler = Compiler::new(EngineAlgebra, grammar.clone());
        let mut aliases = HashMap::new();
        let mut alias_failures = Vec::new();
        for layer in grammar.layers() {
            for r in layer.aliases() {
                match compile_alias(&compiler, r) {
                    Ok(entry) => {
                        aliases.insert(r.alias.clone(), entry);
                    }
                    Err(e) => alias_failures.push(e),
                }
            }
        }
        CoreParsers {
            grammar,
            compiler,
            cache: Mutex::new(HashMap::new()),
            aliases,
            alias_failures,
            toolchain: ToolchainParsers::new(),
        }
    }

    /// The grammar the parsers are compiled from.
    pub fn grammar(&self) -> &Arc<Grammar> {
        &self.grammar
    }

    /// The compiler.
    pub fn compiler(&self) -> &EngineCompiler {
        &self.compiler
    }

    /// The parser of the registration (`cat`, `decl`), compiled from its record once; a record
    /// of origin `builtin` is wrapped as `addBuiltinParser` wraps it
    /// ([`super::quotation::registration_parser`]: `evalInsideQuot declName p`).
    pub fn parser(&self, cat: &Name, decl: &Name) -> Result<Parser, String> {
        let key = (cat.clone(), decl.clone());
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&key)
        {
            return hit.clone();
        }
        let compiled = match self.grammar.parser(cat, decl) {
            Some(entry) => self
                .compiler
                .compile_tree(&entry.tree)
                .map(|p| registration_parser(entry, p))
                .map_err(|e| format!("{cat}:{decl}: {e}")),
            None => Err(format!("{cat}:{decl}: no parser record")),
        };
        self.cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, compiled.clone());
        compiled
    }
}

impl ParserBuilder for CoreParsers {
    fn entry_parser(&self, spec: &EntrySpec) -> Result<Parser, ParserConstError> {
        self.parser(&spec.cat, &spec.decl)
            .map_err(|message| ParserConstError::Failed {
                decl_name: spec.decl.clone(),
                message,
            })
    }

    fn alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.aliases.get(alias)
    }

    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        self.compiler
            .parser_of_const(decl_name)
            .map(|(leading, parser)| ParserConst { leading, parser })
            .map_err(|e| ParserConstError::Failed {
                decl_name: decl_name.clone(),
                message: e.to_string(),
            })
    }

    fn toolchain_parser(&self, app: &ToolchainApp) -> ParserFn {
        self.toolchain.parser_fn(&self.compiler, app)
    }
}

/// Why the toolchain environment could not be built.
#[derive(Clone, Debug)]
pub enum CoreEngineError {
    /// A shipped file does not read.
    Record(String),
    /// A registration's parser or the module header does not compile.
    Compile(String),
}

impl fmt::Display for CoreEngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreEngineError::Record(e) => write!(f, "shipped grammar: {e}"),
            CoreEngineError::Compile(e) => write!(f, "compile: {e}"),
        }
    }
}

impl std::error::Error for CoreEngineError {}

impl From<RecordError> for CoreEngineError {
    fn from(e: RecordError) -> Self {
        CoreEngineError::Record(e.to_string())
    }
}

/// The toolchain environment with its parsers and frontend.
#[derive(Clone)]
pub struct CoreEngine {
    /// The environment view after `import Lean, Lake`.
    pub env: StateEnv,
    /// The module header and the command loop.
    pub frontend: EngineFrontend,
    /// The builder of the parsers (shared by `env`).
    pub parsers: Arc<CoreParsers>,
}

#[derive(Deserialize)]
struct NamespacesLine {
    module: Name,
    names: Vec<Name>,
}

/// The registered namespaces of the shipped toolchain dump (`core.namespaces.jsonl`).
pub fn core_namespaces() -> Result<ModuleNamespaces, CoreEngineError> {
    let mut out = ModuleNamespaces::new();
    for (i, line) in embedded::CORE_NAMESPACES.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let rec: NamespacesLine = serde_json::from_str(line).map_err(|e| {
            CoreEngineError::Record(format!("core.namespaces.jsonl:{}: {e}", i + 1))
        })?;
        out.add(&rec.module, rec.names);
    }
    Ok(out)
}

/// **The toolchain environment** (see the [module documentation](self)).
pub fn core_engine() -> Result<CoreEngine, CoreEngineError> {
    let grammar = Arc::new(embedded::core_grammar()?);
    let parsers = Arc::new(CoreParsers::new(grammar.clone()));
    let positions: HashMap<Name, u32> = embedded::CORE_MODULES
        .lines()
        .filter(|l| !l.is_empty())
        .enumerate()
        .filter_map(|(i, m)| Some((Name::from_display(m).ok()?, u32::try_from(i).ok()?)))
        .collect();
    let position = |m: &Name| positions.get(m).copied();
    let mut state = OrderedState::new();
    let mut scoped = ScopedIndex::new();
    let mut consts = ConstTable::new();
    for layer in grammar.layers() {
        for cat in layer.categories() {
            let decl = CategoryDecl {
                decl_name: cat.decl.clone(),
                behavior: cat.behavior,
            };
            // The toolchain declares no scoped category (every category record is global).
            if cat.scope == Scope::Global {
                state.add_category(cat.name.clone(), decl);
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
                        .map_err(CoreEngineError::Compile)?;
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
                    let module = position(&spec.reg_module).unwrap_or(u32::MAX);
                    let index = spec.reg_index.unwrap_or(0);
                    scoped.add_imported(
                        ns.clone(),
                        Placed {
                            item: ScopedItem::Parser(Arc::new(spec.clone())),
                            module,
                            index,
                        },
                    );
                }
                EntryScope::Local => {}
            }
        }
    }
    let namespaces = core_namespaces()?;
    let loaded: Arc<[bool]> = Arc::from(vec![true; namespaces.modules().len()]);
    let env = StateEnv::new(
        state,
        Arc::new(scoped),
        NamespaceSet::from_modules(Arc::new(namespaces), loaded),
        Arc::new(consts),
        Name::anonymous(),
        parsers.clone(),
    );
    let frontend = EngineFrontend::from_compiler(parsers.compiler(), &embedded::builtin_tokens())
        .map_err(|e| CoreEngineError::Compile(e.to_string()))?;
    Ok(CoreEngine {
        env,
        frontend,
        parsers,
    })
}
