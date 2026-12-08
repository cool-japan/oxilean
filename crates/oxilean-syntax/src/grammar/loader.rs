//! **The loader**: dump files as layers of definitions, and [`Grammar`], the [`ConstSource`] over
//! them.
//!
//! A [`GrammarLayer`] holds what one dump defines: its `parser` records (indexed by (`cat`,
//! `decl`)), `def`, `category`, `alias`, `mapping` and `const` records. A [`Grammar`] stacks the
//! layers in the order the environment builds them: the toolchain (`core.jsonl` with
//! `core.aliases.jsonl`), Mathlib (`mathlib.jsonl` with `mathlib.aliases.jsonl`), then the
//! per-file dump of one source file.
//!
//! The loader takes **text** (it never opens a file; the crate builds for
//! `wasm32-unknown-unknown`). It reads parser records into [`ParserEntry`], which has no field
//! for the values the compiler computes (`first_tokens`, `filed`, `tokens`, `first_tokens_eval`):
//! those fields of a dump line are ignored, so that nothing computed from a loaded grammar can be
//! a copy of them.
//!
//! # Loader rules (traps found in review)
//!
//! 1. A parser record is keyed by (`cat`, `decl`), never by `decl` or by `kind`: several records
//!    share a kind (`<cat>.quot` all have kind `Lean.Parser.Term.quot`), some have a kind that is
//!    not their `decl`, and some have none.
//! 2. A constant may be defined by a parser record instead of a `def` record (the `parser` and
//!    `ref` nodes of a tree name such constants: `Lean.Parser.Term.quot`,
//!    `Lean.Parser.Attr.grindGen`, `Mathlib.Tactic.subscriptTerm`, …).
//! 3. A `def` record without a tree (a stub of a per-file dump: `"error":"no value"`, or an
//!    `opaque` "no definition" record) never shadows a definition with a tree or a parser record
//!    of a lower layer.

use super::compile::{AliasDef, ConstDef, ConstSource};
use super::records::{
    AliasRecord, CategoryRecord, ConstRecord, DefBody, DefRecord, HeaderRecord, MappingRecord,
    RecordError, Scope,
};
use super::tree::{ExprTree, Tree};
use crate::name::Name;
use crate::parser::{Prec, Prio};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;

/// Which dump a layer comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerKind {
    /// The toolchain (`core`).
    Core,
    /// Mathlib (`mathlib`).
    Mathlib,
    /// The per-file dump of one source file.
    File,
}

/// A `parser` record as the loader keeps it: the registration and the tree, **without** the
/// fields the compiler computes (`first_tokens`, `filed`, `tokens`, `first_tokens_eval`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ParserEntry {
    /// The category.
    pub cat: Name,
    /// The declaration registered.
    pub decl: Name,
    /// The node kind, when the dump knows it (it may differ from `decl`, or be absent).
    #[serde(default)]
    pub kind: Option<Name>,
    /// Leading (`true`) or trailing.
    pub leading: bool,
    /// The precedence of the node, when there is one.
    #[serde(default)]
    pub prec: Option<Prec>,
    /// The left-hand precedence of a trailing node.
    #[serde(default)]
    pub lhs_prec: Option<Prec>,
    /// The priority of the registration.
    pub prio: Prio,
    /// How it was registered (`builtin`, `attribute`, …).
    pub origin: String,
    /// `global`, `local` or `scoped`.
    pub scope: Scope,
    /// The namespace of a scoped registration.
    #[serde(default)]
    pub ns: Option<Name>,
    /// The module of the registration.
    pub reg_module: Name,
    /// *v2.* The position of the entry among the entries of `reg_module` (the order of
    /// registration; [`super::ParserRecord::reg_index`]); absent for a local registration and in
    /// format 1.
    #[serde(default)]
    pub reg_index: Option<u32>,
    /// The module of the declaration.
    pub module: Name,
    /// The source file of the declaration.
    pub file: String,
    /// First line of the declaration.
    #[serde(default)]
    pub line: Option<u32>,
    /// Every definition and primitive the tree mentions.
    #[serde(default)]
    pub refs: Vec<Name>,
    /// `descr` or `expr`.
    pub tree_form: String,
    /// The tree.
    pub tree: Tree,
}

/// One line of a dump file, as the loader reads it.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Line {
    Header(Box<HeaderRecord>),
    Category(Box<CategoryRecord>),
    Parser(Box<ParserEntry>),
    Def(Box<DefRecord>),
    Alias(Box<AliasRecord>),
    Const(ConstRecord),
    Mapping(MappingRecord),
    #[serde(other)]
    Other,
}

/// The (`cat`, `decl`) key of a parser record.
pub type ParserKey = (Name, Name);

/// What one dump defines.
#[derive(Clone, Debug)]
pub struct GrammarLayer {
    kind: LayerKind,
    header: Option<HeaderRecord>,
    parsers: Vec<ParserEntry>,
    parser_index: HashMap<ParserKey, usize>,
    duplicate_keys: Vec<ParserKey>,
    parsers_by_decl: HashMap<Name, usize>,
    defs: HashMap<Name, Arc<DefRecord>>,
    duplicate_defs: Vec<Name>,
    categories: HashMap<Name, CategoryRecord>,
    aliases: HashMap<Name, AliasRecord>,
    alias_values: HashMap<Name, Arc<ExprTree>>,
    mappings: HashMap<Name, Arc<MappingRecord>>,
    consts: HashMap<Name, ConstRecord>,
}

impl GrammarLayer {
    /// An empty layer.
    pub fn new(kind: LayerKind) -> GrammarLayer {
        GrammarLayer {
            kind,
            header: None,
            parsers: Vec::new(),
            parser_index: HashMap::new(),
            duplicate_keys: Vec::new(),
            parsers_by_decl: HashMap::new(),
            defs: HashMap::new(),
            duplicate_defs: Vec::new(),
            categories: HashMap::new(),
            aliases: HashMap::new(),
            alias_values: HashMap::new(),
            mappings: HashMap::new(),
            consts: HashMap::new(),
        }
    }

    /// A layer with the records of `text` (the contents of one or more `.jsonl` files).
    pub fn parse(kind: LayerKind, text: &str) -> Result<GrammarLayer, RecordError> {
        let mut layer = GrammarLayer::new(kind);
        layer.add_text(text)?;
        Ok(layer)
    }

    /// Adds the records of `text`, one per non-empty line. Records of types the compiler does not
    /// use (`root`, `namespaces`) are skipped.
    pub fn add_text(&mut self, text: &str) -> Result<(), RecordError> {
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let record: Line = serde_json::from_str(line).map_err(|error| RecordError {
                line: index + 1,
                message: error.to_string(),
            })?;
            self.add(record);
        }
        Ok(())
    }

    fn add(&mut self, line: Line) {
        match line {
            Line::Header(header) => {
                if self.header.is_none() {
                    self.header = Some(*header);
                }
            }
            Line::Category(category) => {
                self.categories.insert(category.name.clone(), *category);
            }
            Line::Parser(entry) => self.add_parser(*entry),
            Line::Def(def) => {
                let name = def.name.clone();
                if self.defs.insert(name.clone(), Arc::new(*def)).is_some() {
                    self.duplicate_defs.push(name);
                }
            }
            Line::Alias(alias) => {
                match &alias.value {
                    Some(value) => {
                        self.alias_values
                            .insert(alias.alias.clone(), Arc::new(value.clone()));
                    }
                    None => {
                        self.alias_values.remove(&alias.alias);
                    }
                }
                self.aliases.insert(alias.alias.clone(), *alias);
            }
            Line::Const(constant) => {
                self.consts.insert(constant.name.clone(), constant);
            }
            Line::Mapping(mapping) => {
                self.mappings
                    .insert(mapping.name.clone(), Arc::new(mapping));
            }
            Line::Other => {}
        }
    }

    fn add_parser(&mut self, entry: ParserEntry) {
        let key = (entry.cat.clone(), entry.decl.clone());
        let index = self.parsers.len();
        match self.parser_index.entry(key) {
            std::collections::hash_map::Entry::Occupied(slot) => {
                self.duplicate_keys.push(slot.key().clone());
            }
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(index);
            }
        }
        self.parsers_by_decl
            .entry(entry.decl.clone())
            .or_insert(index);
        self.parsers.push(entry);
    }

    /// Which dump the layer comes from.
    pub fn kind(&self) -> LayerKind {
        self.kind
    }

    /// The first `header` record.
    pub fn header(&self) -> Option<&HeaderRecord> {
        self.header.as_ref()
    }

    /// The parser records, in file order.
    pub fn parsers(&self) -> &[ParserEntry] {
        &self.parsers
    }

    /// The parser record with this (`cat`, `decl`) key (the first one, if the key repeats).
    pub fn parser(&self, cat: &Name, decl: &Name) -> Option<&ParserEntry> {
        self.parser_index
            .get(&(cat.clone(), decl.clone()))
            .map(|&i| &self.parsers[i])
    }

    /// The distinct (`cat`, `decl`) keys.
    pub fn parser_keys(&self) -> impl Iterator<Item = &ParserKey> {
        self.parser_index.keys()
    }

    /// Keys met more than once (each repetition once).
    pub fn duplicate_keys(&self) -> &[ParserKey] {
        &self.duplicate_keys
    }

    /// The `def` record of `name`.
    pub fn def(&self, name: &Name) -> Option<&DefRecord> {
        self.defs.get(name).map(|def| &**def)
    }

    /// The `def` records.
    pub fn defs(&self) -> impl Iterator<Item = &DefRecord> {
        self.defs.values().map(|def| &**def)
    }

    /// Names with more than one `def` record in this layer.
    pub fn duplicate_defs(&self) -> &[Name] {
        &self.duplicate_defs
    }

    /// The `category` records.
    pub fn categories(&self) -> impl Iterator<Item = &CategoryRecord> {
        self.categories.values()
    }

    /// The `alias` records.
    pub fn aliases(&self) -> impl Iterator<Item = &AliasRecord> {
        self.aliases.values()
    }

    /// The `const` records (the parser-typed constants of the environment).
    pub fn consts(&self) -> impl Iterator<Item = &ConstRecord> {
        self.consts.values()
    }

    /// Whether this layer gives `name` a definition of its own: a parser record, or a `def`
    /// record with a tree or native code (an `opaque` stub or an unavailable record does not
    /// count; [`Grammar`] uses those only when no lower layer defines the constant). This is
    /// the `owns` of a layered compiler ([`super::Compiler::layered`]) for the top layer.
    pub fn defines_const(&self, name: &Name) -> bool {
        self.parsers_by_decl.contains_key(name)
            || self
                .defs
                .get(name)
                .is_some_and(|def| matches!(from_def(def), Found::Def(_)))
    }
}

/// A definition found in a layer, before the layer rules are applied.
enum Found {
    /// A definition with a tree, or native code: final.
    Def(ConstDef),
    /// A `def` record without a tree: used only if no lower layer defines the constant.
    Stub(ConstDef),
}

fn from_def(def: &DefRecord) -> Found {
    match def.body() {
        DefBody::Descr { trailing, tree } => Found::Def(ConstDef::Descr {
            trailing,
            tree: Arc::new(tree.clone()),
        }),
        DefBody::Expr { params, body } => Found::Def(ConstDef::Expr {
            params: Arc::from(params.to_vec()),
            body: Arc::new(body.clone()),
        }),
        DefBody::Opaque if def.error.is_none() && !is_missing_definition(def) => {
            Found::Def(ConstDef::Native)
        }
        DefBody::Opaque => Found::Stub(ConstDef::Unavailable(format!(
            "opaque without definition: {}",
            def.reason.as_deref().unwrap_or("no reason given")
        ))),
        DefBody::Unavailable => Found::Stub(ConstDef::Unavailable(format!(
            "{}{}",
            def.form,
            def.error
                .as_deref()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default()
        ))),
    }
}

/// The per-file `opaque` records of constants whose body the per-file run could not see
/// (`reason` "no definition …"): stubs, not native code.
fn is_missing_definition(def: &DefRecord) -> bool {
    def.reason
        .as_deref()
        .is_some_and(|reason| reason.starts_with("no definition"))
}

fn from_parser(entry: &ParserEntry) -> ConstDef {
    match &entry.tree {
        Tree::Descr(tree) => ConstDef::Descr {
            trailing: !entry.leading,
            tree: Arc::new(tree.clone()),
        },
        Tree::Expr(body) => ConstDef::Expr {
            params: Arc::from(Vec::new()),
            body: Arc::new(body.clone()),
        },
    }
}

/// **The grammar of an environment**: layers, lowest first, and the [`ConstSource`] over them.
#[derive(Clone, Debug, Default)]
pub struct Grammar {
    layers: Vec<Arc<GrammarLayer>>,
}

impl Grammar {
    /// A grammar without layers.
    pub fn new() -> Grammar {
        Grammar::default()
    }

    /// Adds a layer on top.
    pub fn push(&mut self, layer: GrammarLayer) {
        self.layers.push(Arc::new(layer));
    }

    /// Adds a layer shared with other grammars on top (the toolchain and Mathlib layers under
    /// the per-file layer of each file).
    pub fn push_shared(&mut self, layer: Arc<GrammarLayer>) {
        self.layers.push(layer);
    }

    /// The layers, lowest first.
    pub fn layers(&self) -> &[Arc<GrammarLayer>] {
        &self.layers
    }

    /// The parser record (`cat`, `decl`), from the highest layer that has it.
    pub fn parser(&self, cat: &Name, decl: &Name) -> Option<&ParserEntry> {
        self.layers.iter().rev().find_map(|l| l.parser(cat, decl))
    }

    fn find(&self, name: &Name) -> Option<ConstDef> {
        let mut stub: Option<ConstDef> = None;
        for layer in self.layers.iter().rev() {
            if let Some(def) = layer.defs.get(name) {
                match from_def(def) {
                    Found::Def(found) => return Some(found),
                    Found::Stub(found) => {
                        stub.get_or_insert(found);
                    }
                }
            }
            if let Some(&i) = layer.parsers_by_decl.get(name) {
                return Some(from_parser(&layer.parsers[i]));
            }
        }
        stub
    }
}

impl ConstSource for Grammar {
    fn const_def(&self, name: &Name) -> Option<ConstDef> {
        self.find(name)
    }

    fn alias(&self, alias: &Name) -> Option<AliasDef> {
        let (layer, record) = self
            .layers
            .iter()
            .rev()
            .find_map(|layer| layer.aliases.get(alias).map(|record| (layer, record)))?;
        Some(AliasDef {
            decl: record.decl.clone(),
            arity: record.arity,
            value: layer.alias_values.get(alias).cloned(),
        })
    }

    fn is_category(&self, cat: &Name) -> bool {
        self.layers
            .iter()
            .any(|layer| layer.categories.contains_key(cat))
    }

    fn mapping(&self, name: &Name) -> Option<Arc<MappingRecord>> {
        self.layers
            .iter()
            .rev()
            .find_map(|layer| layer.mappings.get(name).cloned())
    }

    fn leading(&self, name: &Name) -> Option<bool> {
        for layer in self.layers.iter().rev() {
            if let Some(constant) = layer.consts.get(name) {
                return Some(constant.is_leading());
            }
            if let Some(&i) = layer.parsers_by_decl.get(name) {
                return Some(layer.parsers[i].leading);
            }
            if let Some(DefBody::Descr { trailing, .. }) = layer.defs.get(name).map(|d| d.body()) {
                return Some(!trailing);
            }
        }
        None
    }
}

impl<S: ConstSource + ?Sized> ConstSource for Arc<S> {
    fn const_def(&self, name: &Name) -> Option<ConstDef> {
        (**self).const_def(name)
    }

    fn alias(&self, alias: &Name) -> Option<AliasDef> {
        (**self).alias(alias)
    }

    fn is_category(&self, cat: &Name) -> bool {
        (**self).is_category(cat)
    }

    fn mapping(&self, name: &Name) -> Option<Arc<MappingRecord>> {
        (**self).mapping(name)
    }

    fn leading(&self, name: &Name) -> Option<bool> {
        (**self).leading(name)
    }
}
