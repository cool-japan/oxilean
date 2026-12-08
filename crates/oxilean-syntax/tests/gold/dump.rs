//! **The grammar dump as the instrument reads it**: layers, per-file dumps, and the resolution
//! of gold's active entries.
//!
//! # Resolution (review-modes F7, F10; confirmed C1)
//!
//! Gold's kind sets hold `<category>:<declaration>` entries. An entry resolves to the `parser`
//! record with that **(category, declaration)** key: in the per-file dump of the file, else in
//! the Mathlib dump, else in the toolchain dump. A record is a *registration*: it has the
//! priority, leading or trailing, the scope and the place of registration. Never:
//!
//! * by the `kind` field (52 records have a kind that differs from their declaration, 12 have
//!   none; several `<cat>.quot` records share one kind): planted as [`Resolution::ByKind`];
//! * by a `def` record of the same name (the private `ParserDescr` definitions of local syntax
//!   are in the environment dump, but a definition is no registration: no category, priority or
//!   scope): planted as [`Resolution::PrivateDefs`];
//! * per-file `opaque` stubs never shadow a definition of a lower layer (the loader's rule 3).
//!
//! # Layouts
//!
//! * format 2 (`grammar-v2`): `core.*` (toolchain), `mathlib.*`, per-file dumps at
//!   `local/mathlib/<key>.jsonl` for Mathlib, Archive and Counterexamples files and
//!   `local/packages/<key>.jsonl` for package files (the key without `.lean`);
//! * format 1 (the study's dump, `w7/grammar`): `core.jsonl`, `mathlib.jsonl`,
//!   `local/<key>.jsonl` (Mathlib, Archive, Counterexamples only). Its trees hold `expr` leaves
//!   that cannot be compiled, so its token tables come from the records' stored `tokens` (what
//!   the reviewers' `gtok.py` did); format 2 compiles every record and requires the compiled
//!   tokens to equal the stored ones.

use super::reader::is_mathlib_key;
use oxilean_syntax::env::{CategoryDecl, EntrySpec};
use oxilean_syntax::grammar::{
    Compiler, Grammar, GrammarCompiler, GrammarLayer, InfoAlgebra, LayerKind, ParserEntry,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{FirstTokens, LeadingIdentBehavior, ParserInfo};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// How gold entries are resolved: the rule, or one of the planted faults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// By (category, declaration) through the file's layers (the rule).
    Decl,
    /// FAULT: by (category, `kind` field).
    ByKind,
    /// FAULT: without the per-file dump; a declaration with a `def` record in the environment
    /// dump (the private definitions of local syntax) counts as resolved.
    PrivateDefs,
}

/// The fields of a `parser` record the instrument reads without compiling (formats 1 and 2).
#[derive(Clone, Debug, Deserialize)]
pub struct RawParser {
    pub cat: Name,
    pub decl: Name,
    #[serde(default)]
    pub kind: Option<Name>,
    pub leading: bool,
    pub prio: u32,
    pub tokens: Vec<String>,
    pub origin: String,
    pub scope: String,
    #[serde(default)]
    pub ns: Option<Name>,
    pub reg_module: Name,
    #[serde(default)]
    pub reg_index: Option<u32>,
    #[serde(default)]
    pub active: Option<bool>,
    /// Where the record is filed: `tokens` or `any`.
    #[serde(default)]
    pub filed: Option<String>,
    /// `{"k": …, "toks": […]}` (format 2; absent in format 1).
    #[serde(default)]
    pub first_tokens: Option<serde_json::Value>,
    /// The source file of the declaration (format 2).
    #[serde(default)]
    pub file: Option<String>,
    /// The first line of the declaration (format 2).
    #[serde(default)]
    pub line: Option<usize>,
    /// The last line of the declaration (format 2).
    #[serde(default)]
    pub end_line: Option<usize>,
    /// Per-file dumps: the line of the command that added the parser.
    #[serde(default)]
    pub cmd_line: Option<usize>,
}

impl RawParser {
    /// The stored first tokens (`toks`), empty when there are none.
    pub fn first_token_list(&self) -> Vec<String> {
        self.first_tokens
            .as_ref()
            .and_then(|f| f.get("toks"))
            .and_then(serde_json::Value::as_array)
            .map(|l| {
                l.iter()
                    .filter_map(|t| t.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Deserialize)]
struct TypeOnly {
    #[serde(rename = "type")]
    ty: String,
}

#[derive(Deserialize)]
struct RawDef {
    name: Name,
}

#[derive(Deserialize)]
struct RawCategory {
    name: Name,
    #[serde(default)]
    decl: Option<Name>,
    #[serde(default)]
    behavior: LeadingIdentBehavior,
}

/// The raw records of one dump file.
#[derive(Default)]
pub struct RawLayer {
    /// Parser records in file order.
    pub parsers: Vec<RawParser>,
    by_decl: HashMap<(Name, Name), usize>,
    by_kind: HashMap<(Name, Name), usize>,
    /// Names of `def` records.
    pub defs: HashSet<Name>,
    /// Names of `category` records.
    pub categories: HashSet<Name>,
    /// The declaration and behaviour of each `category` record (`addParserCategory`).
    pub category_decls: HashMap<Name, CategoryDecl>,
}

impl RawLayer {
    /// Reads the raw records of `text`.
    pub fn parse(text: &str, origin: &str) -> RawLayer {
        let mut layer = RawLayer::default();
        for (n, line) in text.lines().enumerate() {
            if line.is_empty() {
                continue;
            }
            let ty: TypeOnly =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{origin}:{}: {e}", n + 1));
            match ty.ty.as_str() {
                "parser" => {
                    let p: RawParser = serde_json::from_str(line)
                        .unwrap_or_else(|e| panic!("{origin}:{}: {e}", n + 1));
                    let at = layer.parsers.len();
                    layer
                        .by_decl
                        .entry((p.cat.clone(), p.decl.clone()))
                        .or_insert(at);
                    if let Some(kind) = &p.kind {
                        layer
                            .by_kind
                            .entry((p.cat.clone(), kind.clone()))
                            .or_insert(at);
                    }
                    layer.parsers.push(p);
                }
                "def" => {
                    let d: RawDef = serde_json::from_str(line)
                        .unwrap_or_else(|e| panic!("{origin}:{}: {e}", n + 1));
                    layer.defs.insert(d.name);
                }
                "category" => {
                    let c: RawCategory = serde_json::from_str(line)
                        .unwrap_or_else(|e| panic!("{origin}:{}: {e}", n + 1));
                    layer.category_decls.insert(
                        c.name.clone(),
                        CategoryDecl {
                            decl_name: c.decl.unwrap_or_else(Name::anonymous),
                            behavior: c.behavior,
                        },
                    );
                    layer.categories.insert(c.name);
                }
                _ => {}
            }
        }
        layer
    }

    /// The record of (`cat`, `decl`) of this file (the first of the key), read without the
    /// loader.
    pub fn find_decl(&self, cat: &Name, decl: &Name) -> Option<&RawParser> {
        self.find(cat, decl, false)
    }

    fn find(&self, cat: &Name, name: &Name, by_kind: bool) -> Option<&RawParser> {
        let index = if by_kind {
            &self.by_kind
        } else {
            &self.by_decl
        };
        index
            .get(&(cat.clone(), name.clone()))
            .map(|&i| &self.parsers[i])
    }
}

/// Where an entry was resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Core,
    Mathlib,
    File,
    /// A `def` record (only under [`Resolution::PrivateDefs`]): no registration.
    Def,
}

/// A resolved gold entry.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub source: Source,
    /// The registration (absent for [`Source::Def`]).
    pub spec: Option<Arc<EntrySpec>>,
    /// The information the instrument derives for it: compiled (format 2) or from the stored
    /// fields (format 1).
    pub info: Arc<ParserInfo>,
    /// The stored `tokens` of the record (empty for a `def`).
    pub stored_tokens: Arc<Vec<String>>,
    /// Format 2: the compiled tokens differ from the stored ones (as multisets).
    pub compiled_differs: bool,
}

/// A grammar dump root.
pub struct DumpRoot {
    pub root: PathBuf,
    pub format: u32,
    pub core: RawLayer,
    pub mathlib: RawLayer,
    /// Format 2: the loaded toolchain and Mathlib layers.
    pub grammar: Option<Arc<Grammar>>,
    core_layer: Option<Arc<GrammarLayer>>,
    mathlib_layer: Option<Arc<GrammarLayer>>,
    cache: Mutex<HashMap<(Name, Name, u8), Option<Resolved>>>,
    /// Module order of the toolchain (`core.modules.txt`).
    pub core_modules: HashMap<Name, u32>,
    /// Module order of the Mathlib environment (`mathlib.modules.txt`).
    pub mathlib_modules: HashMap<Name, u32>,
    /// The parsers of the toolchain and Mathlib layers, compiled on demand once per pass
    /// ([`super::builder::BaseParsers`]).
    base_parsers: std::sync::OnceLock<Option<Arc<super::builder::BaseParsers>>>,
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn read_opt(path: &Path) -> String {
    if path.exists() {
        read(path)
    } else {
        String::new()
    }
}

/// The format of the dump in `root` (the `format` of the header of `core.jsonl`, 1 if absent).
pub fn dump_format(root: &Path) -> u32 {
    let text = read(&root.join("core.jsonl"));
    let first = text.lines().next().unwrap_or_default();
    let header: serde_json::Value = serde_json::from_str(first).expect("a header line");
    header
        .get("format")
        .and_then(serde_json::Value::as_u64)
        .map_or(1, |f| u32::try_from(f).unwrap_or(0))
}

fn module_positions(text: &str) -> HashMap<Name, u32> {
    text.lines()
        .filter(|l| !l.is_empty())
        .enumerate()
        .map(|(i, l)| {
            (
                Name::from_display(l).expect("a module name"),
                u32::try_from(i).unwrap_or(u32::MAX),
            )
        })
        .collect()
}

impl DumpRoot {
    /// The dump named by `OXILEAN_GRAMMAR_ROOT`; panics when it is missing or incomplete.
    pub fn from_env() -> DumpRoot {
        let root = super::dir_var(super::ENV_GRAMMAR_ROOT);
        assert!(
            root.join("core.jsonl").exists() && root.join("mathlib.jsonl").exists(),
            "{} has no core.jsonl and mathlib.jsonl",
            root.display()
        );
        DumpRoot::load(&root)
    }

    /// Loads a dump root of format 1 or 2.
    pub fn load(root: &Path) -> DumpRoot {
        let format = dump_format(root);
        let core_text = read(&root.join("core.jsonl"));
        let mathlib_text = read(&root.join("mathlib.jsonl"));
        let core = RawLayer::parse(&core_text, "core.jsonl");
        let mathlib = RawLayer::parse(&mathlib_text, "mathlib.jsonl");
        let (grammar, core_layer, mathlib_layer) = if format >= 2 {
            let load = |main: &str, env: &str, kind: LayerKind| {
                let mut layer =
                    GrammarLayer::parse(kind, main).unwrap_or_else(|e| panic!("{env}.jsonl: {e}"));
                for side in ["aliases", "mappings", "consts"] {
                    layer
                        .add_text(&read_opt(&root.join(format!("{env}.{side}.jsonl"))))
                        .unwrap_or_else(|e| panic!("{env}.{side}.jsonl: {e}"));
                }
                Arc::new(layer)
            };
            let core_layer = load(&core_text, "core", LayerKind::Core);
            let mathlib_layer = load(&mathlib_text, "mathlib", LayerKind::Mathlib);
            let mut grammar = Grammar::new();
            grammar.push_shared(core_layer.clone());
            grammar.push_shared(mathlib_layer.clone());
            (
                Some(Arc::new(grammar)),
                Some(core_layer),
                Some(mathlib_layer),
            )
        } else {
            (None, None, None)
        };
        DumpRoot {
            root: root.to_path_buf(),
            format,
            core,
            mathlib,
            grammar,
            core_layer,
            mathlib_layer,
            cache: Mutex::new(HashMap::new()),
            core_modules: module_positions(&read_opt(&root.join("core.modules.txt"))),
            mathlib_modules: module_positions(&read_opt(&root.join("mathlib.modules.txt"))),
            base_parsers: std::sync::OnceLock::new(),
        }
    }

    /// The compiled parsers and aliases of the toolchain and Mathlib layers (format 2; `None`
    /// for format 1, whose trees cannot be compiled), shared by every file of a pass.
    pub fn base_parsers(&self) -> Option<Arc<super::builder::BaseParsers>> {
        self.base_parsers
            .get_or_init(|| {
                self.grammar
                    .as_ref()
                    .map(|g| Arc::new(super::builder::BaseParsers::new(g.clone())))
            })
            .clone()
    }

    /// The per-file dump of a gold key in this root's layout.
    pub fn local_path(&self, key: &str) -> PathBuf {
        let stem = key.trim_end_matches(".lean");
        let local = self.root.join("local");
        if self.format >= 2 {
            if is_mathlib_key(key) {
                local.join("mathlib").join(format!("{stem}.jsonl"))
            } else {
                local.join("packages").join(format!("{stem}.jsonl"))
            }
        } else {
            local.join(format!("{stem}.jsonl"))
        }
    }

    /// The file's view of the dump: the toolchain and Mathlib layers and its per-file dump.
    pub fn file(&self, key: &str) -> FileDump<'_> {
        let path = self.local_path(key);
        let (raw, grammar) = if path.exists() {
            let text = read(&path);
            let raw = RawLayer::parse(&text, &path.display().to_string());
            let grammar = self.grammar.as_ref().map(|base| {
                let mut g = Grammar::new();
                for layer in base.layers() {
                    g.push_shared(layer.clone());
                }
                g.push(
                    GrammarLayer::parse(LayerKind::File, &text)
                        .unwrap_or_else(|e| panic!("{}: {e}", path.display())),
                );
                Arc::new(g)
            });
            (Some(raw), grammar)
        } else {
            (None, self.grammar.clone())
        };
        FileDump {
            root: self,
            local: raw,
            grammar,
            local_cache: HashMap::new(),
        }
    }

    fn layer_entry(&self, source: Source, cat: &Name, decl: &Name) -> Option<&ParserEntry> {
        let layer = match source {
            Source::Core => self.core_layer.as_ref()?,
            Source::Mathlib => self.mathlib_layer.as_ref()?,
            _ => return None,
        };
        layer.parser(cat, decl)
    }

    /// `true` when the category has a `category` record in the toolchain or Mathlib dump.
    pub fn has_category(&self, cat: &Name) -> bool {
        self.core.categories.contains(cat) || self.mathlib.categories.contains(cat)
    }

    /// The declaration of a category of the toolchain or Mathlib dump (Mathlib's record wins).
    pub fn category_decl(&self, cat: &Name) -> Option<CategoryDecl> {
        self.mathlib
            .category_decls
            .get(cat)
            .or_else(|| self.core.category_decls.get(cat))
            .cloned()
    }
}

fn info_from_stored(raw: &RawParser) -> ParserInfo {
    let tokens: Vec<oxilean_syntax::token::Token> =
        raw.tokens.iter().map(|t| Arc::from(t.as_str())).collect();
    let mut info = ParserInfo::with_first_tokens(FirstTokens::Unknown);
    info.collect_tokens = Some(Arc::new(
        move |out: &mut Vec<oxilean_syntax::token::Token>| out.extend(tokens.iter().cloned()),
    ));
    info
}

pub fn spec_of(raw: &RawParser) -> EntrySpec {
    EntrySpec {
        cat: raw.cat.clone(),
        decl: raw.decl.clone(),
        leading: raw.leading,
        prio: raw.prio,
        scope: match raw.scope.as_str() {
            "scoped" => oxilean_syntax::env::EntryScope::Scoped(raw.ns.clone().unwrap_or_default()),
            "local" => oxilean_syntax::env::EntryScope::Local,
            _ => oxilean_syntax::env::EntryScope::Global,
        },
        reg_module: raw.reg_module.clone(),
        reg_index: raw.reg_index,
        builtin: raw.origin == "builtin",
    }
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// One file's view of the dump.
pub struct FileDump<'a> {
    root: &'a DumpRoot,
    /// The per-file dump, if there is one.
    pub local: Option<RawLayer>,
    grammar: Option<Arc<Grammar>>,
    local_cache: HashMap<(Name, Name), Option<Resolved>>,
}

impl FileDump<'_> {
    /// The file's grammar: the toolchain and Mathlib layers with the per-file layer on top
    /// when there is a per-file dump (format 2 only).
    pub fn grammar(&self) -> Option<&Arc<Grammar>> {
        self.grammar.as_ref()
    }

    /// The dump root.
    pub fn root(&self) -> &DumpRoot {
        self.root
    }

    fn compile(
        &self,
        grammar: &Arc<Grammar>,
        entry: &ParserEntry,
        raw: &RawParser,
    ) -> (Arc<ParserInfo>, bool) {
        match Compiler::new(InfoAlgebra, grammar.clone()).compile_tree(&entry.tree) {
            Ok(info) => {
                let differs = sorted(info.tokens().iter().map(|t| t.to_string()).collect())
                    != sorted(raw.tokens.clone());
                (Arc::new(info), differs)
            }
            // A record that does not compile is a defect of the compiler or the data (the
            // grammar gate has none); its tokens are then not derived at all.
            Err(_) => (Arc::new(ParserInfo::default()), true),
        }
    }

    fn resolved(&self, source: Source, raw: &RawParser) -> Resolved {
        let (info, compiled_differs) = match (&self.grammar, source) {
            (Some(_), Source::File) => {
                let grammar = self.grammar.clone().expect("format 2 has a grammar");
                let layer = grammar.layers().last().cloned().expect("a per-file layer");
                match layer.parser(&raw.cat, &raw.decl) {
                    Some(entry) => self.compile(&grammar, entry, raw),
                    None => (Arc::new(ParserInfo::default()), true),
                }
            }
            (Some(_), _) => {
                let base = self.root.grammar.clone().expect("format 2 has a grammar");
                match self.root.layer_entry(source, &raw.cat, &raw.decl) {
                    Some(entry) => self.compile(&base, entry, raw),
                    None => (Arc::new(ParserInfo::default()), true),
                }
            }
            (None, _) => (Arc::new(info_from_stored(raw)), false),
        };
        Resolved {
            source,
            spec: Some(Arc::new(spec_of(raw))),
            info,
            stored_tokens: Arc::new(raw.tokens.clone()),
            compiled_differs,
        }
    }

    /// Resolves the gold entry (`cat`, `decl`) by the rule `how`.
    pub fn resolve(&mut self, cat: &Name, decl: &Name, how: Resolution) -> Option<Resolved> {
        let by_kind = how == Resolution::ByKind;
        let use_local = how != Resolution::PrivateDefs;
        if use_local {
            if let Some(raw) = self.local.as_ref().and_then(|l| l.find(cat, decl, by_kind)) {
                let key = (cat.clone(), decl.clone());
                if let Some(hit) = self.local_cache.get(&key) {
                    return hit.clone();
                }
                let r = Some(self.resolved(Source::File, raw));
                self.local_cache.insert(key, r.clone());
                return r;
            }
        }
        let tag = match how {
            Resolution::Decl => 0u8,
            Resolution::ByKind => 1,
            Resolution::PrivateDefs => 2,
        };
        let key = (cat.clone(), decl.clone(), tag);
        if let Some(hit) = self
            .root
            .cache
            .lock()
            .expect("the cache lock is not poisoned")
            .get(&key)
        {
            return hit.clone();
        }
        let found = if let Some(raw) = self.root.mathlib.find(cat, decl, by_kind) {
            Some(self.resolved(Source::Mathlib, raw))
        } else if let Some(raw) = self.root.core.find(cat, decl, by_kind) {
            Some(self.resolved(Source::Core, raw))
        } else if how == Resolution::PrivateDefs
            && (self.root.mathlib.defs.contains(decl) || self.root.core.defs.contains(decl))
        {
            // The planted fault does its best: the definition's parser is compiled, so its
            // tokens are those of the registration it stands in for.
            let info = self
                .root
                .grammar
                .clone()
                .and_then(|g| {
                    Compiler::new(InfoAlgebra, g)
                        .parser_of_const(decl)
                        .ok()
                        .map(|(_, info)| info)
                })
                .unwrap_or_default();
            Some(Resolved {
                source: Source::Def,
                spec: None,
                info: Arc::new(info),
                stored_tokens: Arc::new(Vec::new()),
                compiled_differs: false,
            })
        } else {
            None
        };
        self.root
            .cache
            .lock()
            .expect("the cache lock is not poisoned")
            .insert(key, found.clone());
        found
    }

    /// The declaration of a category of the file's layers (its own dump first).
    pub fn category_decl(&self, cat: &Name) -> Option<CategoryDecl> {
        self.local
            .as_ref()
            .and_then(|l| l.category_decls.get(cat).cloned())
            .or_else(|| self.root.category_decl(cat))
    }

    /// `true` when the category has a `category` record in the file's layers.
    pub fn has_category(&self, cat: &Name) -> bool {
        self.root.has_category(cat)
            || self
                .local
                .as_ref()
                .is_some_and(|l| l.categories.contains(cat))
    }
}
