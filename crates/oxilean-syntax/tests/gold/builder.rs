//! **The parsers the instrument files** (W8 leftovers, L1): every entry the mode-G driver and
//! the choice gate put into an [`oxilean_syntax::env::OrderedState`] (the header's entries, the
//! entries of each command, the scoped entries an activation adds) and every parser alias of the
//! environment view carries the information computed from its record by the crate's one
//! compiler, [`Compiler`] with the information algebra [`InfoAlgebra`].
//!
//! Since phase 3b the compiler's algebra is the engine's ([`EngineAlgebra`]): every parser has
//! its information *and* its function, so the snapshot a driver hands to
//! [`oxilean_syntax::engine::EngineFrontend`] parses with the entries the instrument filed. The
//! information is the same value the information algebra computes (gate G-b of phase 3a), so
//! the W8 gates read the same; the planted faults of the information ([`InfoPlant`]) change
//! `info` and keep the function.
//!
//! * [`BaseParsers`]: the toolchain and Mathlib layers, compiled on demand and once per pass
//!   (one compiler with its table of constants; a cache of the compiled records by
//!   (category, declaration)); the aliases, each evaluated once from its value.
//! * [`CompiledParsers`]: one file's [`ParserBuilder`]: the per-file layer on top of the base
//!   (a record of the file's own dump is compiled with the file's grammar by a **layered**
//!   compiler, [`Compiler::layered`]: the constants of the per-file layer are evaluated for the
//!   file, every other one is the base compiler's value, evaluated once per pass), the aliases
//!   the file's environment has.
//!
//! A registration whose record the file's layers do not hold, or whose record does not
//! compile, has no parser: [`ParserBuilder::entry_parser`] answers an error, never a default.

use super::dump::{DumpRoot, RawParser};
use oxilean_syntax::engine::core_env::compile_alias as compile_engine_alias;
use oxilean_syntax::engine::quotation::registration_parser;
use oxilean_syntax::engine::toolchain::{ToolchainApp, ToolchainParsers};
use oxilean_syntax::engine::EngineAlgebra;
use oxilean_syntax::env::{EntrySpec, ParserBuilder};
use oxilean_syntax::grammar::{
    Compiler, Grammar, GrammarCompiler, GrammarLayer, LayerKind, OwnsConst, ParserEntry,
};
use oxilean_syntax::module::ModuleOrder;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    AliasEntry, Parser, ParserConst, ParserConstError, ParserFn, ParserInfo,
};
use oxilean_syntax::token::Token;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// The compiled information of a record, or why there is none.
pub type InfoResult = Result<Arc<ParserInfo>, Arc<str>>;

/// A function that does nothing (the function of the W8 instrument before the engine existed;
/// kept for tests that need a parser by its information only).
pub fn stand_in_fn() -> ParserFn {
    Arc::new(|_, _| {})
}

/// The parser of an information value (with the stand-in function).
pub fn parser_of(info: &ParserInfo) -> Parser {
    Parser::new(info.clone(), stand_in_fn())
}

/// The compiler of the instrument: the engine's algebra over a grammar.
pub type EngineCompiler = Compiler<EngineAlgebra, Arc<Grammar>>;

/// A compiled record: the parser (information and function) with its information shared.
pub type ParserResult = Result<(Parser, Arc<ParserInfo>), Arc<str>>;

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
    /// FAULT (W8 leftovers check, F4): a token that another record also carries is removed from
    /// one record's information: the token of [`BaseParsers::shared_token`]. Gold's token set
    /// is a union and does not see it.
    DropSharedToken,
    /// FAULT (F4): a token that exists in another record is added to one record's information:
    /// [`BaseParsers::added_token`].
    AddExistingToken,
    /// FAULT (W8 leftovers check, F1): the entries an activation adds are built without
    /// information ([`ParserBuilder::entry_parser`] only; the entries of the header and of each
    /// command keep theirs).
    ActivationAbsent,
}

/// The records a file's builder handed out: the keys seen and the information handed, in order.
type HandedLedger = (HashSet<(RecordOrigin, Name, Name)>, Vec<Handed>);

/// Which record of the file's layers gives an entry its information.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecordOrigin {
    /// The toolchain dump (`core.jsonl`).
    Core,
    /// The Mathlib dump (`mathlib.jsonl`).
    Mathlib,
    /// The file's own per-file dump.
    File,
}

impl RecordOrigin {
    /// The name used in reports.
    pub fn name(self) -> &'static str {
        match self {
            RecordOrigin::Core => "core",
            RecordOrigin::Mathlib => "mathlib",
            RecordOrigin::File => "file",
        }
    }
}

/// One record whose information the builder handed out (I3): its origin, key and the
/// information as handed out (after a planted fault).
#[derive(Clone)]
pub struct Handed {
    /// Where the record is.
    pub origin: RecordOrigin,
    /// The category.
    pub cat: Name,
    /// The declaration.
    pub decl: Name,
    /// The information handed out.
    pub info: Arc<ParserInfo>,
}

/// The parser of `entry` compiled by `compiler`, filed as Lean files it (a builtin
/// registration wrapped by `evalInsideQuot`, [`registration_parser`]).
fn compile_entry(compiler: &EngineCompiler, entry: &ParserEntry) -> ParserResult {
    compiler
        .compile_tree(&entry.tree)
        .map(|p| registration_parser(entry, p))
        .map(|p| {
            let info = Arc::new(p.info.clone());
            (p, info)
        })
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

/// The alias entry of a record, its value evaluated by `compiler` (the engine's evaluation:
/// [`oxilean_syntax::engine::core_env::compile_alias`]).
fn compile_alias(
    compiler: &EngineCompiler,
    r: &oxilean_syntax::grammar::AliasRecord,
) -> Result<AliasEntry<Parser>, Arc<str>> {
    compile_engine_alias(compiler, r).map_err(|e| Arc::from(e.as_str()))
}

/// The toolchain and Mathlib layers of a pass, compiled with one compiler.
pub struct BaseParsers {
    grammar: Arc<Grammar>,
    compiler: EngineCompiler,
    cache: Mutex<HashMap<(Name, Name), ParserResult>>,
    /// Every alias record of both layers, in layer order.
    pub aliases: Vec<CompiledAlias>,
    /// The records of the base layers whose filing in a state was already looked at (I3: the
    /// first filing of each record in a pass is checked in the state's tables).
    first_filed: Mutex<HashSet<(RecordOrigin, Name, Name)>>,
    /// The category antiquotations (`mkCategoryAntiquotParser kind`) of the base compiler.
    toolchain: ToolchainParsers,
}

impl BaseParsers {
    /// The compiler of the base grammar; the aliases evaluated.
    pub fn new(grammar: Arc<Grammar>) -> BaseParsers {
        let compiler = Compiler::new(EngineAlgebra, grammar.clone());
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
            first_filed: Mutex::new(HashSet::new()),
            toolchain: ToolchainParsers::new(),
        }
    }

    /// The layer whose record of (`cat`, `decl`) [`BaseParsers::info`] compiles: Mathlib's
    /// first, then the toolchain's.
    pub fn origin(&self, cat: &Name, decl: &Name) -> Option<RecordOrigin> {
        let layers = self.grammar.layers();
        for kind in [LayerKind::Mathlib, LayerKind::Core] {
            if layers
                .iter()
                .any(|l| l.kind() == kind && l.parser(cat, decl).is_some())
            {
                return Some(if kind == LayerKind::Mathlib {
                    RecordOrigin::Mathlib
                } else {
                    RecordOrigin::Core
                });
            }
        }
        None
    }

    /// Whether the filing of a base record was already looked up in this pass.
    pub fn was_filed(&self, origin: RecordOrigin, cat: &Name, decl: &Name) -> bool {
        self.first_filed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(&(origin, cat.clone(), decl.clone()))
    }

    /// `true` the first time a base record is filed in this pass (its filing in the state's
    /// tables is then checked once).
    pub fn first_filing(&self, origin: RecordOrigin, cat: &Name, decl: &Name) -> bool {
        self.first_filed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert((origin, cat.clone(), decl.clone()))
    }

    /// The compiled information of the record (`cat`, `decl`) of the toolchain or Mathlib
    /// layer (Mathlib's first, as the dump reader resolves); `None` when neither holds one.
    pub fn info(&self, cat: &Name, decl: &Name) -> Option<InfoResult> {
        self.compiled(cat, decl).map(|r| r.map(|(_, info)| info))
    }

    /// The base compiler (shared by the layered compilers of the files).
    pub fn compiler(&self) -> &EngineCompiler {
        &self.compiler
    }

    /// The number of constants the base compiler evaluated so far in this pass.
    pub fn evaluated_count(&self) -> usize {
        self.compiler.evaluated_count()
    }

    /// Phase 3d: the names of the constants the base compiler evaluated so far in this pass.
    pub fn evaluated_names(&self) -> Vec<String> {
        self.compiler.evaluated_names()
    }

    /// The compiled parser of the record (`cat`, `decl`) of the toolchain or Mathlib layer.
    pub fn compiled(&self, cat: &Name, decl: &Name) -> Option<ParserResult> {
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

impl BaseParsers {
    /// The token of the planted fault [`InfoPlant::DropSharedToken`], by a rule over the data:
    /// the first parser record of the toolchain layer (in record order) registered at
    /// initialisation (`builtin`) whose stored tokens include one that another `builtin` record
    /// of the toolchain also carries (so that the token stays in every token table); that
    /// record's first such token.
    pub fn shared_token(dump: &DumpRoot) -> Option<(Name, Name, String)> {
        let mut carriers: HashMap<&str, u32> = HashMap::new();
        for raw in dump.core.parsers.iter().filter(|r| r.origin == "builtin") {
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
                    .find(|t| carriers.get(t.as_str()).is_some_and(|n| *n >= 2))
                    .map(|t| (raw.cat.clone(), raw.decl.clone(), t.clone()))
            })
    }

    /// The token of the planted fault [`InfoPlant::AddExistingToken`], by a rule over the data:
    /// the record of [`BaseParsers::shared_token`] and the first stored token of the next
    /// `builtin` parser record of the toolchain layer (record order) that the record does not
    /// carry.
    pub fn added_token(dump: &DumpRoot) -> Option<(Name, Name, String)> {
        let (cat, decl, _) = BaseParsers::shared_token(dump)?;
        let builtin: Vec<&RawParser> = dump
            .core
            .parsers
            .iter()
            .filter(|raw| raw.origin == "builtin")
            .collect();
        let at = builtin
            .iter()
            .position(|raw| raw.cat == cat && raw.decl == decl)?;
        let own = &builtin[at].tokens;
        builtin[at + 1..].iter().find_map(|raw| {
            raw.tokens
                .iter()
                .find(|t| !own.contains(t))
                .map(|t| (cat.clone(), decl.clone(), t.clone()))
        })
    }
}

/// The per-file layer of a [`CompiledParsers`].
struct FileLayer {
    layer: Arc<GrammarLayer>,
    compiler: EngineCompiler,
    cache: Mutex<HashMap<(Name, Name), ParserResult>>,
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
    /// The records whose information was handed out for this file, each once, in order (I3).
    handed: Mutex<HandedLedger>,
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
            (top.kind() == LayerKind::File).then(|| {
                let own = top.clone();
                let owns: OwnsConst = Arc::new(move |n: &Name| own.defines_const(n));
                FileLayer {
                    layer: top.clone(),
                    compiler: Compiler::layered(
                        EngineAlgebra,
                        g.clone(),
                        base.compiler.clone(),
                        owns,
                    ),
                    cache: Mutex::new(HashMap::new()),
                }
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
        let lone = match plant {
            InfoPlant::DropOneToken => BaseParsers::lone_token(dump),
            InfoPlant::DropSharedToken => BaseParsers::shared_token(dump),
            InfoPlant::AddExistingToken => BaseParsers::added_token(dump),
            _ => None,
        };
        CompiledParsers {
            base,
            file,
            aliases,
            alias_failures,
            plant,
            lone,
            handed: Mutex::new((HashSet::new(), Vec::new())),
        }
    }

    /// The records whose information this builder handed out so far (each once, in order),
    /// taken: the next call returns only those handed out after it.
    pub fn take_handed(&self) -> Vec<Handed> {
        let mut handed = self.handed.lock().unwrap_or_else(|p| p.into_inner());
        std::mem::take(&mut handed.1)
    }

    /// The origin of the record of the registration (`cat`, `decl`): the file's own record
    /// first, then Mathlib's, then the toolchain's (the order of [`CompiledParsers::info`]).
    pub fn origin(&self, cat: &Name, decl: &Name) -> Option<RecordOrigin> {
        if self
            .file
            .as_ref()
            .is_some_and(|f| f.layer.parser(cat, decl).is_some())
        {
            return Some(RecordOrigin::File);
        }
        self.base.origin(cat, decl)
    }

    /// The aliases of the file's environment.
    pub fn alias_entries(&self) -> impl Iterator<Item = (&Name, &AliasEntry<Parser>)> {
        self.aliases.iter()
    }

    /// The shared base of the builder.
    pub fn base(&self) -> &Arc<BaseParsers> {
        &self.base
    }

    /// The number of constants the file's layered compiler evaluated itself (the constants of
    /// its per-file layer it reached); 0 without a per-file dump.
    pub fn file_evaluated_count(&self) -> usize {
        self.file
            .as_ref()
            .map_or(0, |f| f.compiler.evaluated_count())
    }

    /// The compiled information of the registration (`cat`, `decl`): the file's own record
    /// first, then Mathlib's, then the toolchain's (after the planted fault).
    pub fn info(&self, cat: &Name, decl: &Name) -> InfoResult {
        self.compiled(cat, decl).map(|(_, info)| info)
    }

    /// The compiled parser of the registration (`cat`, `decl`), with the planted fault applied
    /// to its information (its function is kept).
    pub fn compiled(&self, cat: &Name, decl: &Name) -> ParserResult {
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
                None => self.base.compiled(cat, decl),
            },
            None => self.base.compiled(cat, decl),
        };
        let (parser, info) = found.unwrap_or_else(|| {
            Err(Arc::from(
                format!("{cat}:{decl}: no parser record").as_str(),
            ))
        })?;
        let info = match self.plant {
            InfoPlant::Absent => Arc::new(ParserInfo::default()),
            InfoPlant::DropOneToken | InfoPlant::DropSharedToken => match &self.lone {
                Some((c, d, token)) if c == cat && d == decl => {
                    Arc::new(without_token(&info, token))
                }
                _ => info,
            },
            InfoPlant::AddExistingToken => match &self.lone {
                Some((c, d, token)) if c == cat && d == decl => Arc::new(with_token(&info, token)),
                _ => info,
            },
            InfoPlant::None | InfoPlant::ActivationAbsent => info,
        };
        if let Some(origin) = self.origin(cat, decl) {
            let mut handed = self.handed.lock().unwrap_or_else(|p| p.into_inner());
            if handed.0.insert((origin, cat.clone(), decl.clone())) {
                handed.1.push(Handed {
                    origin,
                    cat: cat.clone(),
                    decl: decl.clone(),
                    info: info.clone(),
                });
            }
        }
        let parser = Parser::new((*info).clone(), parser.func);
        Ok((parser, info))
    }

    /// The parser of a registration (its information after the planted fault, its function).
    pub fn parser(&self, cat: &Name, decl: &Name) -> Result<Parser, ParserConstError> {
        self.compiled(cat, decl)
            .map(|(parser, _)| parser)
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

/// `info` with `token` appended to its collected tokens.
fn with_token(info: &ParserInfo, token: &str) -> ParserInfo {
    let mut out = info.clone();
    let inner = info.collect_tokens.clone();
    let token: Token = Arc::from(token);
    out.collect_tokens = Some(Arc::new(move |acc: &mut Vec<Token>| {
        if let Some(f) = &inner {
            f(acc);
        }
        acc.push(token.clone());
    }));
    out
}

impl ParserBuilder for CompiledParsers {
    /// The parser of a registration an activation adds (and of every scoped entry the
    /// environment view activates). Under [`InfoPlant::ActivationAbsent`] it has no
    /// information.
    fn entry_parser(&self, spec: &EntrySpec) -> Result<Parser, ParserConstError> {
        if self.plant == InfoPlant::ActivationAbsent {
            return self
                .parser(&spec.cat, &spec.decl)
                .map(|p| Parser::new(ParserInfo::default(), p.func));
        }
        self.parser(&spec.cat, &spec.decl)
    }

    fn alias(&self, alias: &Name) -> Option<&AliasEntry<Parser>> {
        self.aliases.get(alias)
    }

    /// `evalParserConst` through the same compiler (the file's layered compiler when it has a
    /// per-file dump): the constant's parser.
    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        let compiler = match &self.file {
            Some(f) => &f.compiler,
            None => &self.base.compiler,
        };
        compiler
            .parser_of_const(decl_name)
            .map(|(leading, parser)| ParserConst { leading, parser })
            .map_err(|e| ParserConstError::Failed {
                decl_name: decl_name.clone(),
                message: e.to_string(),
            })
    }

    /// A definition of the toolchain layer applied to arguments (`mkCategoryAntiquotParser
    /// kind`, `mkAntiquot …`, `antiquotExpr`): evaluated by the base compiler, once per
    /// application and pass.
    fn toolchain_parser(&self, app: &ToolchainApp) -> ParserFn {
        self.base.toolchain.parser_fn(&self.base.compiler, app)
    }
}
