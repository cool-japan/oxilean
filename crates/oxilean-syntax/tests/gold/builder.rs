//! **The parsers the instrument files** (W8 leftovers, L1): every entry the mode-G driver and
//! the choice gate put into an [`oxilean_syntax::env::OrderedState`] (the header's entries, the
//! entries of each command, the scoped entries an activation adds) and every parser alias of the
//! environment view carries the information computed from its record by the crate's one
//! compiler, [`Compiler`] with the information algebra [`InfoAlgebra`].
//!
//! The parser *function* is a stand-in ([`stand_in_fn`]) until the engine exists (W9). The
//! route is the one the engine's algebra will take: W9 replaces the algebra (and with it the
//! function), not the driver. There is no second route without information.
//!
//! * [`BaseParsers`]: the toolchain and Mathlib layers, compiled on demand and once per pass
//!   (one compiler with its table of constants; a cache of the compiled records by
//!   (category, declaration)); the aliases, each evaluated once from its value.
//! * [`CompiledParsers`]: one file's [`ParserBuilder`]: the per-file layer on top of the base
//!   (a record of the file's own dump is compiled with the file's grammar, as the dump reader
//!   does), the aliases the file's environment has.
//!
//! A registration whose record the file's layers do not hold, or whose record does not
//! compile, has no parser: [`ParserBuilder::entry_parser`] answers an error, never a default.

use super::dump::DumpRoot;
use oxilean_syntax::env::{EntrySpec, ParserBuilder};
use oxilean_syntax::grammar::{
    Compiler, Grammar, GrammarCompiler, GrammarLayer, InfoAlgebra, LayerKind, ParserEntry, Value,
};
use oxilean_syntax::module::ModuleOrder;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    AliasEntry, AliasValue, Parser, ParserConst, ParserConstError, ParserFn, ParserInfo,
};
use oxilean_syntax::token::Token;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The compiled information of a record, or why there is none.
pub type InfoResult = Result<Arc<ParserInfo>, Arc<str>>;

/// The function of every parser the instrument files: it does nothing. It stays a stand-in until
/// the engine's algebra gives each parser its function (W9).
pub fn stand_in_fn() -> ParserFn {
    Arc::new(|_, _| {})
}

/// The parser of an information value (with the stand-in function).
pub fn parser_of(info: &ParserInfo) -> Parser {
    Parser::new(info.clone(), stand_in_fn())
}

/// A planted defect of the information (fault tests only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoPlant {
    /// No fault.
    None,
    /// FAULT: every entry is filed without information (the instrument before W8 leftovers
    /// L1: empty token tables, no indexed list).
    Absent,
    /// FAULT: one token is removed from one record's information: the token of
    /// [`BaseParsers::lone_token`].
    DropOneToken,
}

/// The information of `entry` compiled by `compiler`.
fn compile_entry(
    compiler: &Compiler<InfoAlgebra, Arc<Grammar>>,
    entry: &ParserEntry,
) -> InfoResult {
    compiler
        .compile_tree(&entry.tree)
        .map(Arc::new)
        .map_err(|e| Arc::from(format!("{}:{}: {e}", entry.cat, entry.decl).as_str()))
}

/// One alias of a layer, evaluated from its value.
pub struct CompiledAlias {
    /// The alias.
    pub alias: Name,
    /// The layer it is recorded in.
    pub layer: LayerKind,
    /// Whether a module of this layer registers it (`new_here`).
    pub new_here: bool,
    /// The module that declares it.
    pub decl_module: Name,
    /// The entry of the environment view, or why its value does not evaluate.
    pub entry: Result<AliasEntry<Parser>, Arc<str>>,
}

/// Applies a compiled function value of an alias to the information of its arguments. An
/// application that fails is a defect of the compiler or of the data: it fails the test that
/// made it, loudly (the alias's signature has no error).
fn apply_alias(alias: &Name, f: &Value<ParserInfo>, args: &[&Parser]) -> Parser {
    let Value::Fn(func) = f else {
        panic!("alias {alias}: its value is no function");
    };
    let values: Vec<Value<ParserInfo>> =
        args.iter().map(|p| Value::Parser(p.info.clone())).collect();
    let info = func(&values)
        .and_then(Value::into_parser)
        .unwrap_or_else(|e| panic!("alias {alias} applied: {e}"));
    parser_of(&info)
}

/// The alias entry of a record, its value evaluated by `compiler`.
fn compile_alias(
    compiler: &Compiler<InfoAlgebra, Arc<Grammar>>,
    r: &oxilean_syntax::grammar::AliasRecord,
) -> Result<AliasEntry<Parser>, Arc<str>> {
    let name = r.alias.clone();
    let tree = r
        .value
        .as_ref()
        .ok_or_else(|| Arc::from(format!("alias {name}: no value").as_str()))?;
    let value = compiler
        .eval_expr(tree, &[])
        .map_err(|e| Arc::from(format!("alias {name}: {e}").as_str()))?;
    let value = match (r.arity, value) {
        (0, Value::Parser(info)) => AliasValue::Const(parser_of(&info)),
        (1, f @ Value::Fn(_)) => {
            AliasValue::Unary(Arc::new(move |p: &Parser| apply_alias(&name, &f, &[p])))
        }
        (2, f @ Value::Fn(_)) => AliasValue::Binary(Arc::new(move |p: &Parser, q: &Parser| {
            apply_alias(&name, &f, &[p, q])
        })),
        (arity, other) => {
            return Err(Arc::from(
                format!(
                    "alias {}: arity {arity}, value a {}",
                    r.alias,
                    other.kind_name()
                )
                .as_str(),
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

/// The toolchain and Mathlib layers of a pass, compiled with one compiler.
pub struct BaseParsers {
    grammar: Arc<Grammar>,
    compiler: Compiler<InfoAlgebra, Arc<Grammar>>,
    cache: Mutex<HashMap<(Name, Name), InfoResult>>,
    /// Every alias record of both layers, in layer order.
    pub aliases: Vec<CompiledAlias>,
}

impl BaseParsers {
    /// The compiler of the base grammar; the aliases evaluated.
    pub fn new(grammar: Arc<Grammar>) -> BaseParsers {
        let compiler = Compiler::new(InfoAlgebra, grammar.clone());
        let mut aliases = Vec::new();
        for layer in grammar.layers() {
            for r in layer.aliases() {
                aliases.push(CompiledAlias {
                    alias: r.alias.clone(),
                    layer: layer.kind(),
                    new_here: r.new_here,
                    decl_module: r.decl_module.clone(),
                    entry: compile_alias(&compiler, r),
                });
            }
        }
        BaseParsers {
            grammar,
            compiler,
            cache: Mutex::new(HashMap::new()),
            aliases,
        }
    }

    /// The compiled information of the record (`cat`, `decl`) of the toolchain or Mathlib
    /// layer (Mathlib's first, as the dump reader resolves); `None` when neither holds one.
    pub fn info(&self, cat: &Name, decl: &Name) -> Option<InfoResult> {
        let key = (cat.clone(), decl.clone());
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&key)
        {
            return Some(hit.clone());
        }
        let entry = self.grammar.parser(cat, decl)?;
        let info = compile_entry(&self.compiler, entry);
        self.cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, info.clone());
        Some(info)
    }

    /// The token of the planted fault [`InfoPlant::DropOneToken`], by a rule over the data: the
    /// first parser record of the toolchain layer (in record order) registered at
    /// initialisation (`builtin`) whose stored tokens include one that no other parser record of
    /// the toolchain and Mathlib dumps carries; that record's first such token.
    pub fn lone_token(dump: &DumpRoot) -> Option<(Name, Name, String)> {
        let mut carriers: HashMap<&str, u32> = HashMap::new();
        for raw in dump.core.parsers.iter().chain(dump.mathlib.parsers.iter()) {
            let mut seen: Vec<&str> = raw.tokens.iter().map(String::as_str).collect();
            seen.sort_unstable();
            seen.dedup();
            for t in seen {
                *carriers.entry(t).or_insert(0) += 1;
            }
        }
        dump.core
            .parsers
            .iter()
            .filter(|raw| raw.origin == "builtin")
            .find_map(|raw| {
                raw.tokens
                    .iter()
                    .find(|t| carriers.get(t.as_str()) == Some(&1))
                    .map(|t| (raw.cat.clone(), raw.decl.clone(), t.clone()))
            })
    }
}

/// The per-file layer of a [`CompiledParsers`].
struct FileLayer {
    layer: Arc<GrammarLayer>,
    compiler: Compiler<InfoAlgebra, Arc<Grammar>>,
    cache: Mutex<HashMap<(Name, Name), InfoResult>>,
}

/// One file's builder of parsers: its layers compiled, its aliases. Shared by every snapshot of
/// the file (an `Arc<dyn ParserBuilder>`).
pub struct CompiledParsers {
    base: Arc<BaseParsers>,
    file: Option<FileLayer>,
    aliases: HashMap<Name, AliasEntry<Parser>>,
    /// The aliases of the file's environment whose value does not evaluate.
    pub alias_failures: Vec<Arc<str>>,
    plant: InfoPlant,
    lone: Option<(Name, Name, String)>,
}

impl CompiledParsers {
    /// The builder of a file: `grammar` is the file's grammar (the base layers with the
    /// per-file layer on top when it has a per-file dump); the aliases are the toolchain's
    /// (registered at initialisation: always present) and those a module of the file's imports
    /// registers (`new_here` in the Mathlib dump: the module that declares the alias registers
    /// it).
    pub fn for_file(
        dump: &DumpRoot,
        grammar: Option<&Arc<Grammar>>,
        order: &ModuleOrder,
        plant: InfoPlant,
    ) -> CompiledParsers {
        let base = dump
            .base_parsers()
            .expect("the driver needs a format-2 dump (OXILEAN_GRAMMAR_ROOT)");
        let file = grammar.and_then(|g| {
            let top = g.layers().last()?;
            (top.kind() == LayerKind::File).then(|| FileLayer {
                layer: top.clone(),
                compiler: Compiler::new(InfoAlgebra, g.clone()),
                cache: Mutex::new(HashMap::new()),
            })
        });
        let mut aliases = HashMap::new();
        let mut alias_failures = Vec::new();
        for a in &base.aliases {
            if a.layer == LayerKind::Mathlib
                && (!a.new_here || !order.get(&a.decl_module).is_some_and(|m| m.has_data))
            {
                continue;
            }
            match &a.entry {
                Ok(entry) => {
                    aliases.insert(a.alias.clone(), entry.clone());
                }
                Err(e) => alias_failures.push(e.clone()),
            }
        }
        let lone = (plant == InfoPlant::DropOneToken)
            .then(|| BaseParsers::lone_token(dump))
            .flatten();
        CompiledParsers {
            base,
            file,
            aliases,
            alias_failures,
            plant,
            lone,
        }
    }

    /// The compiled information of the registration (`cat`, `decl`): the file's own record
    /// first, then Mathlib's, then the toolchain's.
    pub fn info(&self, cat: &Name, decl: &Name) -> InfoResult {
        let found = match &self.file {
            Some(f) => match f.layer.parser(cat, decl) {
                Some(entry) => {
                    let key = (cat.clone(), decl.clone());
                    let mut cache = f.cache.lock().unwrap_or_else(|p| p.into_inner());
                    Some(
                        cache
                            .entry(key)
                            .or_insert_with(|| compile_entry(&f.compiler, entry))
                            .clone(),
                    )
                }
                None => self.base.info(cat, decl),
            },
            None => self.base.info(cat, decl),
        };
        let info = found.unwrap_or_else(|| {
            Err(Arc::from(
                format!("{cat}:{decl}: no parser record").as_str(),
            ))
        })?;
        Ok(match self.plant {
            InfoPlant::None => info,
            InfoPlant::Absent => Arc::new(ParserInfo::default()),
            InfoPlant::DropOneToken => match &self.lone {
                Some((c, d, token)) if c == cat && d == decl => {
                    Arc::new(without_token(&info, token))
                }
                _ => info,
            },
        })
    }

    /// The parser of a registration (with the stand-in function).
    pub fn parser(&self, cat: &Name, decl: &Name) -> Result<Parser, ParserConstError> {
        self.info(cat, decl)
            .map(|info| parser_of(&info))
            .map_err(|message| ParserConstError::Failed {
                decl_name: decl.clone(),
                message: message.to_string(),
            })
    }
}

/// `info` with every occurrence of `token` removed from its collected tokens.
fn without_token(info: &ParserInfo, token: &str) -> ParserInfo {
    let mut out = info.clone();
    let inner = info.collect_tokens.clone();
    let token: Token = Arc::from(token);
    out.collect_tokens = Some(Arc::new(move |acc: &mut Vec<Token>| {
        let mut mine = Vec::new();
        if let Some(f) = &inner {
            f(&mut mine);
        }
        acc.extend(mine.into_iter().filter(|t| *t != token));
    }));
    out
}

impl ParserBuilder for CompiledParsers {
    fn entry_parser(&self, spec: &EntrySpec) -> Result<Parser, ParserConstError> {
        self.parser(&spec.cat, &spec.decl)
    }

    fn alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.aliases.get(alias)
    }

    /// `evalParserConst` through the same compiler (the file's grammar when it has a per-file
    /// dump): the information of the constant's parser, the stand-in function.
    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        let compiler = match &self.file {
            Some(f) => &f.compiler,
            None => &self.base.compiler,
        };
        compiler
            .parser_of_const(decl_name)
            .map(|(leading, info)| ParserConst {
                leading,
                parser: parser_of(&info),
            })
            .map_err(|e| ParserConstError::Failed {
                decl_name: decl_name.clone(),
                message: e.to_string(),
            })
    }
}
