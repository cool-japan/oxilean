//! The records of the grammar dump.
//!
//! This file is part of the **specification of dump format v2** (see [`crate::grammar`]): each
//! type documents one record kind, with one worked example that is run as a test. A record is
//! one line of JSON, an object whose field `type` names the kind.
//!
//! Conventions for all records:
//!
//! * a field that is absent and a field that is `null` mean the same; fields marked *v2* are
//!   absent in v1 files;
//! * names (declarations, kinds, categories, modules, namespaces) are written in Lean's
//!   `Name.toString` form with escaping (`Foo.«term_+_»`); *v2*: a name that this form cannot
//!   express without loss is written as an array of its components (strings and numbers), see
//!   [`crate::name::Name`];
//! * tokens and atoms are plain strings;
//! * line numbers are 1-based lines of `file`, which is relative to the root of its `package`.

use super::tree::{DescrTree, ExprTree, FirstTokensRecord, Tree};
use crate::name::Name;
use crate::parser::{LeadingIdentBehavior, Prec, Prio};
use serde::{Deserialize, Serialize};
use std::fmt;

/// The format version this crate writes and fully understands.
pub const FORMAT_VERSION: u32 = 2;

/// One record (one line) of a grammar dump file.
///
/// | `type` | record | found in |
/// |---|---|---|
/// | `header` | [`HeaderRecord`] | first line of `<env>.jsonl` and of every `local/….jsonl` |
/// | `category` | [`CategoryRecord`] | `<env>.jsonl` |
/// | `root` | [`RootRecord`] | `<env>.jsonl` |
/// | `parser` | [`ParserRecord`] | `<env>.jsonl`, `local/….jsonl` |
/// | `def` | [`DefRecord`] | `<env>.jsonl`, `local/….jsonl` |
/// | `alias` | [`AliasRecord`] | `<env>.aliases.jsonl` |
/// | `const` (v2) | [`ConstRecord`] | `<env>.consts.jsonl`, `local/….jsonl` |
/// | `namespaces` (v2) | [`NamespacesRecord`] | `<env>.namespaces.jsonl`, `local/….jsonl` |
/// | `mapping` (v2) | [`MappingRecord`] | `<env>.mappings.jsonl` |
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Record {
    /// A `header` record.
    Header(Box<HeaderRecord>),
    /// A `category` record.
    Category(Box<CategoryRecord>),
    /// A `root` record.
    Root(Box<RootRecord>),
    /// A `parser` record.
    Parser(Box<ParserRecord>),
    /// A `def` record.
    Def(Box<DefRecord>),
    /// An `alias` record.
    Alias(Box<AliasRecord>),
    /// A `const` record (v2).
    Const(ConstRecord),
    /// A `namespaces` record (v2).
    Namespaces(NamespacesRecord),
    /// A `mapping` record (v2).
    Mapping(MappingRecord),
}

/// A line of a dump file that is not a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordError {
    /// The 1-based line number in the text given to [`Record::read_lines`] (0 for a single line).
    pub line: usize,
    /// What the JSON reader reported.
    pub message: String,
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "grammar dump, line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for RecordError {}

impl Record {
    /// Reads one record from one line of JSON.
    pub fn from_json_line(line: &str) -> Result<Record, RecordError> {
        serde_json::from_str(line).map_err(|error| RecordError {
            line: 0,
            message: error.to_string(),
        })
    }

    /// Writes the record as one line of compact JSON (without the newline).
    pub fn to_json_line(&self) -> Result<String, RecordError> {
        serde_json::to_string(self).map_err(|error| RecordError {
            line: 0,
            message: error.to_string(),
        })
    }

    /// Reads the records of the text of a `.jsonl` file, one per non-empty line, with the line
    /// numbers in the errors.
    pub fn read_lines(text: &str) -> impl Iterator<Item = Result<Record, RecordError>> + '_ {
        text.lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
            .map(|(index, line)| {
                Record::from_json_line(line).map_err(|error| RecordError {
                    line: index + 1,
                    ..error
                })
            })
    }

    /// The value of the `type` field.
    pub fn type_name(&self) -> &'static str {
        match self {
            Record::Header(_) => "header",
            Record::Category(_) => "category",
            Record::Root(_) => "root",
            Record::Parser(_) => "parser",
            Record::Def(_) => "def",
            Record::Alias(_) => "alias",
            Record::Const(_) => "const",
            Record::Namespaces(_) => "namespaces",
            Record::Mapping(_) => "mapping",
        }
    }
}

/// `header`: the first record of a dump file. It describes the run that produced the file.
///
/// There are two shapes, told apart by `env` (an environment dump: everything registered after
/// importing some modules) and `file` (a per-file dump: what one source file registers while it
/// is elaborated).
///
/// *v2*: `format` is `2`. The environment `core` imports `Lean` **and** `Lake` (the whole
/// toolchain), scoped entries included; `mathlib` holds what `import Mathlib` adds to it.
///
/// ```
/// use oxilean_syntax::grammar::Record;
/// let line = r#"{"type":"header","format":2,"env":"core","imports":["Lean","Lake"],
///   "lean_version":"4.37.0-rc1","modules":2484,"categories":30,"aliases":75,"roots":1,
///   "token_count":501,"seconds":{"dump":0.35,"import":0.57},
///   "stats":{"defs":456,"parsers":1180,"fallbacks":{"count":0,"samples":[]},
///            "uncovered_kinds":[],"unlisted_lean_parser_fn_users":[]}}"#;
/// let Record::Header(header) = Record::from_json_line(line).expect("a header") else { panic!() };
/// assert_eq!((header.format_version(), header.env.as_deref()), (2, Some("core")));
///
/// // A per-file header (v1: no `format`).
/// let line = r#"{"type":"header","file":"Archive/MinimalSheffer.lean","module":"Archive.MinimalSheffer",
///   "lean_version":"4.37.0-rc1","import_failed":false,"mode":"full","rerun_reasons":["scope-command-elab-error"],
///   "stats":{"commands":52,"defs":0,"errors":[],"parsers":2,"seconds":4.6}}"#;
/// let Record::Header(header) = Record::from_json_line(line).expect("a header") else { panic!() };
/// assert_eq!(header.format_version(), 1);
/// ```
///
/// The command that produced a dump is not a field: it names directories of the machine it ran
/// on. It is in the `MANIFEST` or `READY` file next to the dump, with placeholders for the
/// locations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeaderRecord {
    /// *v2.* The format version; absent means 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<u32>,
    /// The Lean version that produced the dump.
    pub lean_version: String,
    /// Environment dump: the name of the environment (`core`, `mathlib`); it is the stem of the
    /// file names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    /// Environment dump: the imported root modules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imports: Option<Vec<Name>>,
    /// Environment dump: the number of modules of the environment (lines of
    /// `<env>.modules.txt`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modules: Option<u32>,
    /// Environment dump: the number of `category` records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub categories: Option<u32>,
    /// Environment dump: the number of `alias` records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliases: Option<u32>,
    /// Environment dump: the number of `root` records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roots: Option<u32>,
    /// Environment dump: the number of tokens (lines of `<env>.tokens.txt`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_count: Option<u32>,
    /// Environment dump: run times in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<HeaderSeconds>,
    /// Counts of the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<DumpStats>,
    /// Per-file dump: the source file, relative to the root of its package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Per-file dump: the module name of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<Name>,
    /// Per-file dump: the imports of the file could not be loaded (the file then has no
    /// records).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_failed: Option<bool>,
    /// Per-file dump: how the file was run: `scoped` (only the commands that can change the
    /// grammar are elaborated) or `full` (every command is elaborated). Only a `full` run
    /// writes `const` and `namespaces` records (a `scoped` run replaces declarations by
    /// placeholders, so its constants and namespaces are not Lean's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Per-file dump: why the file was run again in `full` mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rerun_reasons: Option<Vec<String>>,
    /// Per-file dump: the counts of the abandoned `scoped` attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scoped_attempt_stats: Option<DumpStats>,
}

impl HeaderRecord {
    /// The format version of the file: `format`, or 1 when it is absent.
    pub fn format_version(&self) -> u32 {
        self.format.unwrap_or(1)
    }
}

/// The `seconds` of an environment header.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeaderSeconds {
    /// Time to write the dump.
    pub dump: f64,
    /// Time to import the environment.
    pub import: f64,
}

/// The `stats` of a header. Environment dumps and per-file dumps fill different fields.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct DumpStats {
    /// The number of `def` records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defs: Option<u32>,
    /// The number of `parser` records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsers: Option<u32>,
    /// Environment dump: subterms the walker could not describe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallbacks: Option<DumpFallbacks>,
    /// Environment dump: registered kinds no record accounts for, per category (empty in every
    /// pinned dump).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncovered_kinds: Option<Vec<UncoveredKinds>>,
    /// *v2*, environment dump: the parser constants `compileParserDescrCore` maps description
    /// nodes to, read by the dump tool from Lean's implementation of it. The environment that
    /// declares them (`core`) has a `def` record for each one that is not a primitive, whether or
    /// not a built-in parser uses it; the compiler evaluates them like any other constant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descr_consts: Option<Vec<Name>>,
    /// Environment dump: users of parser functions that are in neither the primitive nor the
    /// opaque list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlisted_lean_parser_fn_users: Option<Vec<Name>>,
    /// Environment dump (W9): the parser-typed constants of the environment that no parser,
    /// root, alias or description constant reaches, each given a `def` record after the reached
    /// ones (primitives counted, though a primitive gets no record). 215 for `core`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreached_parser_consts: Option<u32>,
    /// Per-file dump: the number of commands of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<u32>,
    /// Per-file dump: errors met while the file was run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<DumpRunError>>,
    /// Per-file dump: run time in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
}

/// One entry of `stats.uncovered_kinds`: kinds of a category that no `parser` record of the
/// dump produces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncoveredKinds {
    /// The category.
    pub cat: Name,
    /// The kinds.
    pub kinds: Vec<Name>,
}

/// `stats.fallbacks`.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct DumpFallbacks {
    /// How many.
    pub count: u32,
    /// Some of them, as the tool printed them.
    pub samples: Vec<serde_json::Value>,
}

/// One entry of `stats.errors`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DumpRunError {
    /// The line of the command.
    pub line: u32,
    /// The message. Always written: a parse error is reported with its first message, or with
    /// `syntax tree with missing nodes` when Lean's tree has missing nodes without a message.
    pub msg: String,
    /// The phase (`parse`, `elab`, …).
    pub phase: String,
}

/// Where an entry was registered with respect to scoping (Lean's `AttributeKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// In force wherever the module is imported.
    Global,
    /// In force only while its namespace `ns` is open.
    Scoped,
    /// In force until the end of the enclosing section or namespace of the file that declares
    /// it; never exported (per-file dumps only).
    Local,
}

/// `category`: one syntax category of the environment.
///
/// *v2*: `reg_index`. In a per-file dump a category record describes a category the file
/// declares: `origin` `declared`, `module` the file's module, `new_here` `true`, and the counts
/// right after the declaring command. (The per-file category records of v1 had other fields,
/// `cmd_line` and `cmd_kind`; v2 does not write them.)
///
/// ```
/// use oxilean_syntax::grammar::Record;
/// use oxilean_syntax::parser::LeadingIdentBehavior;
/// let line = r#"{"type":"category","name":"doElem","behavior":"default","origin":"builtin",
///   "decl":"Lean.Parser.Category.doElem","module":"Init.Notation","scope":"global","new_here":false,
///   "kinds":35,"leading_table_entries":62,"leading_any":3,"trailing_table_entries":0,"trailing_any":0}"#;
/// let Record::Category(category) = Record::from_json_line(line).expect("a category") else { panic!() };
/// assert_eq!(category.behavior, LeadingIdentBehavior::Default);
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CategoryRecord {
    /// The category (`term`, `command`, `tactic`, …).
    pub name: Name,
    /// Lean's `LeadingIdentBehavior`: `default`, `symbol` or `both`.
    pub behavior: LeadingIdentBehavior,
    /// `builtin` (registered by Lean's own initialisation) or `declared` (`declare_syntax_cat`).
    pub origin: String,
    /// The declaration of the category.
    pub decl: Name,
    /// The module that declares it.
    pub module: Name,
    /// The scope of the registration.
    pub scope: Scope,
    /// Whether the category is declared by a module of this dump (as opposed to a module of an
    /// environment this dump builds on).
    pub new_here: bool,
    /// The number of kinds of the category in this environment.
    pub kinds: u32,
    /// The number of entries of its leading table (parser × first token).
    pub leading_table_entries: u32,
    /// The number of leading parsers tried at every token.
    pub leading_any: u32,
    /// The number of entries of its trailing table.
    pub trailing_table_entries: u32,
    /// The number of trailing parsers tried at every token.
    pub trailing_any: u32,
    /// `false` for a category declared only by scoped entries that are not active in the
    /// environment: it has no tables there, and its counts are 0. Absent otherwise (the
    /// per-file writer of v2 does not write it; v1 per-file dumps wrote whether the category was
    /// active at the end of the file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    /// *v2.* The position of the registration among the entries of `module`, as for
    /// [`ParserRecord::reg_index`]. A declared category (`declare_syntax_cat`) has the index of
    /// its entry. A builtin category has no entry: its index is its position among the builtin
    /// category registrations of `module` in source order (a sequence of its own, separate from
    /// the parser registrations). Per-file dumps: as for parsers (absent for a local
    /// declaration).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reg_index: Option<u32>,
}

/// `root`: a parser that is run directly, not through a category (the module header).
///
/// ```
/// use oxilean_syntax::grammar::Record;
/// let line = r#"{"type":"root","name":"Lean.Parser.Module.header","role":"module header",
///   "first_tokens":{"k":"unknown"},"tokens":["import","module","prelude","public"],
///   "module":"Lean.Parser.Module.Syntax","package":"lean4","file":"Lean/Parser/Module/Syntax.lean","line":26,"end_line":29}"#;
/// let Record::Root(root) = Record::from_json_line(line).expect("a root") else { panic!() };
/// assert_eq!(root.tokens.len(), 4);
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RootRecord {
    /// The parser constant; its tree is the `def` record of this name.
    pub name: Name,
    /// What runs it, in words.
    pub role: String,
    /// Its first tokens.
    pub first_tokens: FirstTokensRecord,
    /// Its tokens (`collectTokens []`), as for [`ParserRecord::tokens`]. For the module header
    /// they are in the token table only while the header is parsed.
    pub tokens: Vec<String>,
    /// The module of the constant.
    pub module: Name,
    /// The package of the module (`lean4`, `mathlib`, `batteries`, …).
    pub package: String,
    /// The source file.
    pub file: String,
    /// First line of the declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Last line of the declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
}

/// `parser`: **one registration of a parser in a category**: one entry of Lean's parser
/// extension. The key of a record is the pair (`cat`, `decl`).
///
/// *v2*: `reg_index`; the trees use the v2 nodes of [`ExprTree`]; scoped registrations of the
/// whole toolchain (Lake included) are present.
///
/// ```
/// use oxilean_syntax::grammar::{Record, Scope};
/// // `scoped infixl:70 " | " => …` in namespace `VeroffAlgebra`
/// let line = r#"{"type":"parser","cat":"term","decl":"VeroffAlgebra.«term_|_»","kind":"VeroffAlgebra.«term_|_»",
///   "leading":false,"prec":70,"lhs_prec":70,"prio":1000,
///   "first_tokens":{"k":"tokens","toks":["|"]},"filed":"tokens","tokens":["|"],
///   "origin":"descr","scope":"scoped","ns":"VeroffAlgebra","reg_module":"Archive.MinimalSheffer","reg_index":3,
///   "module":"Archive.MinimalSheffer","package":"mathlib","file":"Archive/MinimalSheffer.lean","line":48,"end_line":48,
///   "refs":[],"tree_form":"descr",
///   "tree":{"c":"trailingNode","kind":"VeroffAlgebra.«term_|_»","prec":70,"lhsPrec":70,
///           "p":{"c":"binary","alias":"andthen","p":{"c":"symbol","val":" | "},"q":{"c":"cat","cat":"term","prec":71}}}}"#;
/// let Record::Parser(parser) = Record::from_json_line(line).expect("a parser") else { panic!() };
/// assert_eq!((parser.scope, parser.reg_index), (Scope::Scoped, Some(3)));
/// assert_eq!(parser.decl.to_string(), "VeroffAlgebra.«term_|_»");
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParserRecord {
    /// The category the parser is registered in.
    pub cat: Name,
    /// The parser declaration.
    pub decl: Name,
    /// The node kind at the top of the tree; absent when the top is not a node (the kind is
    /// then that of what the tree refers to). Not always equal to `decl`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Name>,
    /// Leading (`true`) or trailing (`false`) parser.
    pub leading: bool,
    /// The precedence of the top node, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prec: Option<Prec>,
    /// Trailing parsers: the minimal precedence of the left operand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lhs_prec: Option<Prec>,
    /// The priority of the registration.
    pub prio: Prio,
    /// Lean's first tokens of the parser: for imported registrations the value stored in the
    /// entry (what Lean files the parser under), for builtin ones the value of the compiled
    /// parser.
    pub first_tokens: FirstTokensRecord,
    /// `tokens`: the parser is in the table of its category under each distinct first token;
    /// `any`: it is in the list tried at every token.
    pub filed: String,
    /// The tokens the parser adds to the token table: Lean's `collectTokens []` list as it is,
    /// in Lean's order and **with duplicates** (this is the list `addParserTokens` folds into
    /// the token table). v1 wrote it sorted and deduplicated.
    pub tokens: Vec<String>,
    /// `builtin` (`@[builtin_…_parser]`), `descr` (a declared description) or `parser` (a
    /// parser-typed constant registered by a parser attribute).
    pub origin: String,
    /// The scope of the registration.
    pub scope: Scope,
    /// The namespace of a scoped registration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<Name>,
    /// The module whose compiled file holds the registration.
    pub reg_module: Name,
    /// Builtin parsers: the declaration that registers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reg_decl: Option<Name>,
    /// *v2.* **Registration order.** The index of this entry among all entries that
    /// `reg_module` adds to the parser extension (tokens, kinds, categories and parsers, global
    /// and scoped, in one sequence starting at 0), which is the order in which Lean replays them
    /// when the module is imported. For builtin parsers: the position among the builtin
    /// registrations of `reg_module`. Entries of different modules are ordered by the position
    /// of the module in `<env>.modules.txt`. Per-file dumps: for an exported registration
    /// (global or scoped) its position among the entries the file adds (`newEntries`: the
    /// number of entries before the command plus its offset in the command); a local
    /// registration is not exported, has no index, and the field is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reg_index: Option<u32>,
    /// The module of the declaration.
    pub module: Name,
    /// The package of the module.
    pub package: String,
    /// The source file of the declaration.
    pub file: String,
    /// First line of the declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Last line of the declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
    /// Every definition and primitive the tree mentions, sorted.
    pub refs: Vec<Name>,
    /// `descr` ("c" tree) or `expr` ("t" tree).
    pub tree_form: String,
    /// The tree.
    pub tree: Tree,
    /// Per-file dumps: `local`, `scoped` or `global`, as written in the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attr_kind: Option<Scope>,
    /// Per-file dumps: the node kind of the command that added the parser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmd_kind: Option<Name>,
    /// Per-file dumps: the line of that command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cmd_line: Option<u32>,
    /// Per-file dumps: `false` for a scoped entry whose namespace was not open when it was
    /// added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    /// Per-file dumps: the candidate priorities when that of a local parser could not be
    /// determined uniquely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prio_candidates: Option<Vec<Prio>>,
    /// The first tokens of the compiled parser when they differ from the stored ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_tokens_eval: Option<FirstTokensRecord>,
    /// Present only when the tool failed on this parser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Present only when evaluating the parser failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eval_error: Option<String>,
}

/// One parameter of a combinator definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParamRecord {
    /// Its index (the `i` of `param` nodes).
    pub i: u32,
    /// Its name.
    pub name: String,
    /// Whether its type is a parser type.
    pub parser: bool,
    /// Its type, as printed.
    #[serde(rename = "type")]
    pub ty: String,
}

/// `def`: a named definition reached from some parser, or (W9) any other constant of the dumped
/// environment whose type is `Parser`, `TrailingParser`, `ParserDescr` or
/// `TrailingParserDescr`, or a function type ending in one of them, so that every constant
/// `evalParserConst` could be asked for has a record (`Lean.Parser.Term.matchAltExpr`, a
/// definition no registered parser uses, is one; the constructors of `ParserDescr` and the
/// primitives are the vocabulary and get none). The definitions reached from parsers come first,
/// in the order they are reached; the others follow, by module order and then name, and their
/// number is `stats.unreached_parser_consts`. Each definition is written once: by the first dump
/// (in the order core, mathlib, per-file) that reaches it.
///
/// `form` says what the record holds:
///
/// * `descr`: a description constant that is not registered itself (`syntax foo := …`):
///   `trailing` and `tree` (a "c" tree);
/// * `expr`: a combinator definition: `params` and `body` (a "t" tree);
/// * `opaque`: a parser written against parser functions: `reason`, `type_pp`, no tree;
/// * `not-a-parser`, `missing`: a referenced name that is no parser or does not exist.
///
/// A per-file dump may hold a tree-less stub (`error`) for a definition whose real record is in
/// an environment dump; **a loader must not let such a stub replace a record with a tree.**
///
/// ```
/// use oxilean_syntax::grammar::{DefBody, Record};
/// let line = r#"{"type":"def","name":"Lean.Parser.leadingNode","form":"expr",
///   "params":[{"i":0,"name":"n","parser":false,"type":"Lean.SyntaxNodeKind"},
///             {"i":1,"name":"prec","parser":false,"type":"Nat"},
///             {"i":2,"name":"p","parser":true,"type":"Lean.Parser.Parser"}],
///   "body":{"t":"prim","name":"Lean.Parser.andthen","args":[
///     {"t":"prim","name":"Lean.Parser.checkPrec","args":[{"t":"param","i":1,"name":"prec"}]},
///     {"t":"prim","name":"Lean.Parser.andthen","args":[
///       {"t":"prim","name":"Lean.Parser.node","args":[{"t":"param","i":0,"name":"n"},{"t":"param","i":2,"name":"p"}]},
///       {"t":"prim","name":"Lean.Parser.setLhsPrec","args":[{"t":"param","i":1,"name":"prec"}]}]}]},
///   "refs":["Lean.Parser.andthen","Lean.Parser.checkPrec","Lean.Parser.node","Lean.Parser.setLhsPrec"],
///   "module":"Lean.Parser.Basic","package":"lean4","file":"Lean/Parser/Basic.lean","line":200,"end_line":201}"#;
/// let Record::Def(def) = Record::from_json_line(line).expect("a def") else { panic!() };
/// assert!(matches!(def.body(), DefBody::Expr { params, .. } if params.len() == 3));
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefRecord {
    /// The definition.
    pub name: Name,
    /// `descr`, `expr`, `opaque`, `not-a-parser` or `missing`.
    pub form: String,
    /// `descr`: whether the description is a trailing one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trailing: Option<bool>,
    /// `descr`: the tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<DescrTree>,
    /// `expr`: the parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Vec<ParamRecord>>,
    /// `expr`: the body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<ExprTree>,
    /// `opaque`: why the definition is not walked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// `opaque`: its type, as printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_pp: Option<String>,
    /// Every definition and primitive the tree mentions, sorted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refs: Option<Vec<Name>>,
    /// Present only when the tool could not describe the definition (per-file stubs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The module of the definition.
    pub module: Name,
    /// The package of the module.
    pub package: String,
    /// The source file.
    pub file: String,
    /// First line of the declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Last line of the declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
}

/// What a `def` record defines, by `form`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DefBody<'a> {
    /// A description.
    Descr {
        /// Whether it is a trailing description.
        trailing: bool,
        /// The tree.
        tree: &'a DescrTree,
    },
    /// A combinator definition.
    Expr {
        /// The parameters.
        params: &'a [ParamRecord],
        /// The body.
        body: &'a ExprTree,
    },
    /// Native code.
    Opaque,
    /// No usable definition: a stub, a missing constant or not a parser.
    Unavailable,
}

impl DefRecord {
    /// The definition by form; [`DefBody::Unavailable`] when the fields of the form are absent.
    pub fn body(&self) -> DefBody<'_> {
        match (self.form.as_str(), &self.tree, &self.body) {
            ("descr", Some(tree), _) => DefBody::Descr {
                trailing: self.trailing.unwrap_or(false),
                tree,
            },
            ("expr", _, Some(body)) => DefBody::Expr {
                params: self.params.as_deref().unwrap_or(&[]),
                body,
            },
            ("opaque", _, _) => DefBody::Opaque,
            _ => DefBody::Unavailable,
        }
    }
}

/// `alias`: a parser alias, the name under which a parser or combinator is used in `syntax`
/// declarations and in the nodes `const`, `unary` and `binary` of a description.
///
/// *v2:* `value` is the **value Lean's alias table holds**: the term given to
/// `Lean.Parser.registerAlias`, as Lean elaborated it, with the `AliasValue` constructor
/// (`const`, `unary`, `binary`) stripped; a parser for arity 0, a function of `arity` parsers
/// otherwise (a `lam`, or a constant applied to fewer arguments than it takes, marked
/// `partial`). It is not always the bare `decl`: `colGt` is `checkColGt "checkColGt"` (the
/// default argument filled in), `notFollowedBy` is `fun x => notFollowedBy x "element"`,
/// `bracketedBinder` is `bracketedBinder false`. The dump tool finds the term in the initializer
/// that registers the alias and checks it against the real table (same aliases, declarations
/// and constructors; same information of the found and the registered value). `native` leaves
/// inside a value are numbered with the alias name as owner (`<alias>#<k>`). A v1 file has no
/// `value`; an alias without one cannot be compiled ([`crate::grammar::CompileError::AliasWithoutValue`]).
///
/// ```
/// use oxilean_syntax::grammar::{ExprTree, Record};
/// let line = r#"{"type":"alias","alias":"colGt","arity":0,"decl":"Lean.Parser.checkColGt",
///   "decl_module":"Lean.Parser.Basic","stack_size":0,"auto_group_args":true,"new_here":true,
///   "value":{"t":"prim","name":"Lean.Parser.checkColGt","args":[{"t":"str","v":"checkColGt"}]}}"#;
/// let Record::Alias(alias) = Record::from_json_line(line).expect("an alias") else { panic!() };
/// assert_eq!((alias.arity, alias.stack_size), (0, Some(0)));
/// assert!(matches!(alias.value, Some(ExprTree::Prim { .. })));
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AliasRecord {
    /// The alias (`many`, `sepBy`, `ident`, `ppSpace`, …).
    pub alias: Name,
    /// 0 (`const`), 1 (`unary`) or 2 (`binary`).
    pub arity: u8,
    /// The parser or combinator it stands for.
    pub decl: Name,
    /// The module of `decl`.
    pub decl_module: Name,
    /// The node kind the alias produces, if it was registered with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Name>,
    /// The number of syntax nodes it pushes; absent when not fixed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_size: Option<u32>,
    /// Whether `syntax` wraps an argument of several items in a group.
    pub auto_group_args: bool,
    /// Whether the alias is registered by a module of this dump.
    pub new_here: bool,
    /// *v2.* The value of the alias as Lean registered it (see above).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<ExprTree>,
}

/// *v2.* `const`: **a constant whose type is a parser type**, with the module that declares it.
/// The file lists every such constant of the environment, registered in a category or not. It
/// is what name resolution of parsers needs (`parserOfStack`, `ParserDescr.parser`, dynamic
/// quotations): whether a name denotes a parser, of which kind, and from which import on.
/// Per-file dumps have `const` records only when made in full mode ([`HeaderRecord::mode`]).
///
/// `ty` is the head constant of the type: `Lean.Parser.Parser`, `Lean.Parser.TrailingParser`,
/// `Lean.ParserDescr` or `Lean.TrailingParserDescr`.
///
/// ```
/// use oxilean_syntax::grammar::Record;
/// let line = r#"{"type":"const","name":"Lean.Parser.Term.binderIdent","module":"Lean.Parser.Term","ty":"Lean.Parser.Parser"}"#;
/// let Record::Const(constant) = Record::from_json_line(line).expect("a const") else { panic!() };
/// assert!(!constant.is_descr() && constant.is_leading());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstRecord {
    /// The constant.
    pub name: Name,
    /// The module that declares it.
    pub module: Name,
    /// The head of its type.
    pub ty: Name,
}

impl ConstRecord {
    /// The constant is a description (`ParserDescr`, `TrailingParserDescr`).
    pub fn is_descr(&self) -> bool {
        matches!(
            self.ty.last_str(),
            Some("ParserDescr" | "TrailingParserDescr")
        )
    }

    /// The constant is a leading parser (`Parser`, `ParserDescr`).
    pub fn is_leading(&self) -> bool {
        matches!(self.ty.last_str(), Some("Parser" | "ParserDescr"))
    }
}

/// *v2.* `namespaces`: **the namespaces a module registers** (the entries the module adds to
/// Lean's namespace extension: declared namespaces and every proper prefix of a declaration
/// name). One record per module that registers any; modules in the order of
/// `<env>.modules.txt`. `open` resolves its argument against these names.
///
/// Environment dumps read the records from the `.olean` files, which were built with
/// asynchronous elaboration; a per-file dump (full mode only) records what an `Elab.async =
/// false` run of the file registers. The per-file set can be larger: prefixes registered by
/// theorems and their auxiliary constants on asynchronous branches do not reach the `.olean`
/// file (measured on Mathlib: 146 names in 38 of 116 modules), and for those Lean's
/// `isNamespace` is `false` after import.
///
/// ```
/// use oxilean_syntax::grammar::Record;
/// let line = r#"{"type":"namespaces","module":"Mathlib.Order.Notation","names":["Order","Order.Notation"]}"#;
/// let Record::Namespaces(namespaces) = Record::from_json_line(line).expect("namespaces") else { panic!() };
/// assert_eq!(namespaces.names.len(), 2);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamespacesRecord {
    /// The module.
    pub module: Name,
    /// The namespaces it registers, in `Name.quickLt` order (the order in which the namespace
    /// extension exports its entries; the registration order is not in the `.olean` file).
    pub names: Vec<Name>,
}

/// *v2.* `mapping`: **a character mapping as data** (Mathlib's
/// `Mathlib.Tactic.Superscript.Mapping`, the tables behind `x²` and `aᵢ`). Both directions are
/// written out because they are two hash maps in Lean. A `mapping` node of a tree refers to the
/// record by `name`.
///
/// ```
/// use oxilean_syntax::grammar::Record;
/// let line = r#"{"type":"mapping","name":"Mathlib.Tactic.Superscript.Mapping.superscript",
///   "module":"Mathlib.Util.Superscript","to_special":[["0","⁰"],["1","¹"]],"to_normal":[["⁰","0"],["¹","1"]]}"#;
/// let Record::Mapping(mapping) = Record::from_json_line(line).expect("a mapping") else { panic!() };
/// assert_eq!(mapping.to_special[1], ['1', '¹']);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingRecord {
    /// The constant that holds the mapping.
    pub name: Name,
    /// The module that declares it.
    pub module: Name,
    /// `toSpecial`: pairs (normal character, special character), sorted by the first.
    pub to_special: Vec<[char; 2]>,
    /// `toNormal`: pairs (special character, normal character), sorted by the first.
    pub to_normal: Vec<[char; 2]>,
}

/// A tab-separated side file with a header row (`<env>.tokens.tsv`, `primitives.tsv`,
/// `opaque.tsv`, `categories.tsv`).
///
/// Only `<env>.tokens.tsv` is input to a loader (columns [`TOKENS_COLUMNS`]: each token of the
/// environment's token table with the module that adds it; scoped tokens are not listed, they
/// are the `tokens` of the scoped `parser` records). The other tables are summaries for people
/// and for checks; everything in them can be computed from the records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TsvTable {
    /// The column names of the header row.
    pub columns: Vec<String>,
    /// The rows; each has as many fields as there are columns.
    pub rows: Vec<Vec<String>>,
}

/// The columns of `<env>.tokens.tsv`.
pub const TOKENS_COLUMNS: &[&str] = &["token", "module"];

/// The columns of `primitives.tsv` (written by `grammardump summaries`): the rows of
/// `primitives.txt` (name, module, arity, reason) and the number of `prim` nodes naming the
/// primitive in the parser trees, `def` bodies and alias values of core, of Mathlib and of all
/// per-file dumps. (Format 1 had a hand-classified `kind` column after `primitive`.)
pub const PRIMITIVES_COLUMNS: &[&str] = &[
    "primitive",
    "module",
    "arity",
    "why_primitive",
    "uses_core",
    "uses_mathlib",
    "uses_local",
];

/// The columns of `opaque.tsv` (written by `grammardump summaries`): one row per `def` record
/// of form `opaque`, with the declarations that reach it through `refs`.
pub const OPAQUE_COLUMNS: &[&str] = &[
    "name",
    "module",
    "location",
    "first_env",
    "reason",
    "type",
    "direct_referrers",
    "reached_from_parsers_count",
    "reached_from_parsers",
];

/// The columns of `categories.tsv` (written by `grammardump summaries`): one row per `category`
/// record of core and Mathlib, with the counts of the parser records filed under it.
pub const CATEGORIES_COLUMNS: &[&str] = &[
    "env",
    "name",
    "leading_ident_behavior",
    "origin",
    "decl",
    "module",
    "scope",
    "active",
    "new_here",
    "kinds",
    "leading_table_entries",
    "leading_any",
    "trailing_table_entries",
    "trailing_any",
    "dumped_leading",
    "dumped_trailing",
    "dumped_global",
    "dumped_scoped",
];

impl TsvTable {
    /// Reads the text of a table. Fields are separated by tabs and are not quoted; a row with
    /// another number of fields than the header is an error.
    pub fn parse(text: &str) -> Result<TsvTable, RecordError> {
        let mut lines = text.lines().enumerate();
        let columns: Vec<String> = match lines.next() {
            Some((_, header)) => header.split('\t').map(str::to_owned).collect(),
            None => {
                return Err(RecordError {
                    line: 1,
                    message: "the header row is missing".to_owned(),
                })
            }
        };
        let mut rows = Vec::new();
        for (index, line) in lines {
            if line.is_empty() {
                continue;
            }
            let row: Vec<String> = line.split('\t').map(str::to_owned).collect();
            if row.len() != columns.len() {
                return Err(RecordError {
                    line: index + 1,
                    message: format!("{} fields, expected {}", row.len(), columns.len()),
                });
            }
            rows.push(row);
        }
        Ok(TsvTable { columns, rows })
    }

    /// The index of a column.
    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column == name)
    }
}
