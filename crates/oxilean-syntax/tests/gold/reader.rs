//! **The streaming reader of the gold dump** (`OXILEAN_GOLD_ROOT`, format in its `_FORMAT.txt`).
//!
//! One file at a time: [`GoldFile::open`] reads the header record, [`GoldFile::next_command`]
//! one command record per call. Every field of both record types is read ([`GoldHeader`],
//! [`GoldCommand`]); the tree stays text until [`GoldCommand::tree`] hands it to `canon`. The
//! complete sets of the header (`_tokensets/`, `_kindsets/`, `_allkindsets/`) are read through a
//! small cache shared by the files ([`SetCache`]), and [`GoldState`] applies the `*_add` /
//! `*_del` lists so that the state each command was parsed with is available, expanded.
//! Memory is bounded by the largest file's records plus the cache.

use oxilean_syntax::canon::{read_tree, ReadTree};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One import of the header, as written.
#[derive(Clone, Debug, Deserialize)]
pub struct GoldImport {
    /// The module named.
    pub module: String,
    /// `public` was written.
    pub public: bool,
    /// `meta` was written.
    pub meta: bool,
    /// `all` was written.
    pub all: bool,
    /// An `.olean` for it exists on the search path.
    pub resolved: bool,
}

/// A message of a header or command record.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct GoldMessage {
    /// `parse`, `elab` or `header`.
    pub phase: String,
    /// `error`.
    #[serde(default)]
    pub severity: String,
    /// Line, from 1.
    pub line: usize,
    /// Column in code points, from 1.
    pub col: usize,
    /// The text.
    pub msg: String,
}

/// Seconds of the run of one file.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct GoldSeconds {
    #[serde(default)]
    pub total: f64,
    #[serde(default)]
    pub import: f64,
    #[serde(default)]
    pub parse: f64,
    #[serde(default)]
    pub elab: f64,
}

/// The `stats` of a header record.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct GoldStats {
    #[serde(default)]
    pub commands: usize,
    #[serde(default)]
    pub elaborated: usize,
    #[serde(default)]
    pub parse_error_commands: usize,
    #[serde(default)]
    pub elab_error_commands: usize,
    #[serde(default)]
    pub decls: HashMap<String, usize>,
    #[serde(default)]
    pub seconds: GoldSeconds,
}

/// The header record (line 1).
#[derive(Clone, Debug, Deserialize)]
pub struct GoldHeader {
    pub file: String,
    pub module: String,
    pub is_module: bool,
    pub imports: Vec<GoldImport>,
    #[serde(default)]
    pub unresolved_imports: Vec<String>,
    pub import_failed: bool,
    #[serde(default)]
    pub header_errors: Vec<GoldMessage>,
    pub header_range: [usize; 2],
    pub header_tree: String,
    pub mode: String,
    #[serde(default)]
    pub rerun_reasons: Vec<String>,
    #[serde(default)]
    pub scoped_attempt: Option<serde_json::Value>,
    #[serde(default)]
    pub elide_body: bool,
    #[serde(default)]
    pub elide_by: bool,
    /// Absent when the import failed.
    #[serde(default)]
    pub tokenset: String,
    #[serde(default)]
    pub token_count: usize,
    #[serde(default)]
    pub kindset: String,
    #[serde(default)]
    pub term_kind_count: usize,
    #[serde(default)]
    pub allkindset: String,
    #[serde(default)]
    pub all_kind_count: usize,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub stats: GoldStats,
    #[serde(default)]
    pub lean_version: String,
}

impl GoldHeader {
    /// The header says `prelude` (no implicit `Init`).
    pub fn is_prelude(&self) -> bool {
        self.header_tree.contains("\"prelude\"")
    }

    /// The header tree, read by `canon`.
    pub fn tree(&self) -> ReadTree {
        read_tree(&self.header_tree).unwrap_or_else(|e| panic!("{}: header tree: {e}", self.file))
    }
}

/// An attribute instance of a declaration.
#[derive(Clone, Debug, Deserialize)]
pub struct GoldAttr {
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub attr_kind: String,
    #[serde(default)]
    pub text: String,
}

/// A declaration of a command.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct GoldDecl {
    pub keyword: String,
    pub name: String,
    #[serde(default)]
    pub modifiers: Vec<String>,
    #[serde(default)]
    pub attrs: Vec<GoldAttr>,
    pub range: [usize; 2],
}

/// A command record (lines 2..).
#[derive(Clone, Debug, Deserialize)]
pub struct GoldCommand {
    pub i: usize,
    pub kind: String,
    pub range: [usize; 2],
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub ns: String,
    pub open: Vec<String>,
    pub tok_add: Vec<String>,
    pub tok_del: Vec<String>,
    pub kind_add: Vec<String>,
    pub kind_del: Vec<String>,
    pub akind_add: Vec<String>,
    pub akind_del: Vec<String>,
    pub cat_add: Vec<String>,
    pub cat_del: Vec<String>,
    #[serde(default)]
    pub scoped_reason: String,
    #[serde(default)]
    pub decls: Vec<GoldDecl>,
    pub elab: bool,
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub errors: Vec<GoldMessage>,
    pub tree: String,
}

impl GoldCommand {
    /// Lean reported a parse error for the command.
    pub fn has_parse_error(&self) -> bool {
        self.errors.iter().any(|e| e.phase == "parse")
    }

    /// The message of its first parse error.
    pub fn parse_error(&self) -> Option<&str> {
        self.errors
            .iter()
            .find(|e| e.phase == "parse")
            .map(|e| e.msg.as_str())
    }

    /// The tree, read by `canon`.
    pub fn tree(&self) -> ReadTree {
        read_tree(&self.tree).unwrap_or_else(|e| panic!("command {}: tree: {e}", self.i))
    }
}

/// **What Lean knows before command `i`** (the typed input of the mode-G driver): the number of
/// the command and the state deltas of record `i`, which describe the parser state the command
/// is parsed in (gold writes the state *before* each command). Nothing of the command itself.
/// The start position is not here: the driver derives it from record `i − 1`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PreCommand {
    pub i: usize,
    pub tok_add: Vec<String>,
    pub tok_del: Vec<String>,
    pub kind_add: Vec<String>,
    pub kind_del: Vec<String>,
    pub akind_add: Vec<String>,
    pub akind_del: Vec<String>,
    pub cat_add: Vec<String>,
    pub cat_del: Vec<String>,
}

/// **The oracle of command `i`**: every other field of the record, what real Lean made of the
/// command. Only the comparison and the elaboration *after* the command was parsed may read it.
#[derive(Clone, Debug, Default)]
pub struct Oracle {
    pub kind: String,
    pub range: [usize; 2],
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub ns: String,
    pub open: Vec<String>,
    pub decls: Vec<GoldDecl>,
    pub elab: bool,
    pub effects: Vec<String>,
    pub errors: Vec<GoldMessage>,
    pub scoped_reason: String,
    pub tree: String,
}

impl Oracle {
    /// Lean reported a parse error for the command.
    pub fn has_parse_error(&self) -> bool {
        self.errors.iter().any(|e| e.phase == "parse")
    }
}

impl GoldCommand {
    /// Splits the record into what Lean knows before the command and the oracle.
    pub fn split(self) -> (PreCommand, Oracle) {
        (
            PreCommand {
                i: self.i,
                tok_add: self.tok_add,
                tok_del: self.tok_del,
                kind_add: self.kind_add,
                kind_del: self.kind_del,
                akind_add: self.akind_add,
                akind_del: self.akind_del,
                cat_add: self.cat_add,
                cat_del: self.cat_del,
            },
            Oracle {
                kind: self.kind,
                range: self.range,
                line: self.line,
                col: self.col,
                end_line: self.end_line,
                ns: self.ns,
                open: self.open,
                decls: self.decls,
                elab: self.elab,
                effects: self.effects,
                errors: self.errors,
                scoped_reason: self.scoped_reason,
                tree: self.tree,
            },
        )
    }
}

/// Splits a `<category>:<kind>` entry at its first `:` (category names contain none).
pub fn split_entry(entry: &str) -> (&str, &str) {
    entry
        .split_once(':')
        .unwrap_or_else(|| panic!("not a <category>:<kind> entry: {entry:?}"))
}

/// A cached set: (directory, hash) and its lines.
type CachedSet = ((&'static str, String), Arc<Vec<String>>);

/// The complete sets of the header (`_tokensets/`, `_kindsets/`, `_allkindsets/`), read through a
/// small cache shared by files.
pub struct SetCache {
    root: PathBuf,
    capacity: usize,
    cached: VecDeque<CachedSet>,
    /// Sets read from disk.
    pub reads: usize,
    /// The header states of the pass (W9 instrument, I5), keyed by what determines them.
    pub headers: super::headers::HeaderCache,
}

impl SetCache {
    /// A cache for the gold dump at `root` keeping the last `capacity` sets.
    pub fn new(root: &Path, capacity: usize) -> SetCache {
        SetCache {
            root: root.to_path_buf(),
            capacity,
            cached: VecDeque::new(),
            reads: 0,
            headers: super::headers::HeaderCache::new(
                super::headers::HeaderMode::Keyed,
                super::headers::HEADER_CACHE_CAPACITY,
            ),
        }
    }

    /// The lines of `<dir>/<hash>.txt` (`dir` one of `_tokensets`, `_kindsets`, `_allkindsets`).
    pub fn get(&mut self, dir: &'static str, hash: &str) -> Arc<Vec<String>> {
        if let Some(at) = self
            .cached
            .iter()
            .position(|((d, h), _)| *d == dir && h == hash)
        {
            let hit = self.cached.remove(at).expect("the position exists");
            let set = hit.1.clone();
            self.cached.push_front(hit);
            return set;
        }
        let path = self.root.join(dir).join(format!("{hash}.txt"));
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let set: Arc<Vec<String>> = Arc::new(
            text.split('\n')
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
        );
        self.reads += 1;
        self.cached
            .push_front(((dir, hash.to_owned()), set.clone()));
        self.cached.truncate(self.capacity);
        set
    }
}

/// The state a command was parsed with, expanded: header sets plus the `*_add` and minus the
/// `*_del` lists of every command up to and including it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoldState {
    /// The token table.
    pub tokens: BTreeSet<String>,
    /// The `term` kinds.
    pub term_kinds: BTreeSet<String>,
    /// The `<category>:<kind>` entries of all categories.
    pub kinds: BTreeSet<String>,
    /// The categories.
    pub categories: BTreeSet<String>,
}

impl GoldState {
    /// The state after the header.
    pub fn after_header(header: &GoldHeader, sets: &mut SetCache) -> GoldState {
        GoldState {
            tokens: sets
                .get("_tokensets", &header.tokenset)
                .iter()
                .cloned()
                .collect(),
            term_kinds: sets
                .get("_kindsets", &header.kindset)
                .iter()
                .cloned()
                .collect(),
            kinds: sets
                .get("_allkindsets", &header.allkindset)
                .iter()
                .cloned()
                .collect(),
            categories: header.categories.iter().cloned().collect(),
        }
    }

    /// Applies the differences of a command record: afterwards `self` is the state that command
    /// was parsed with.
    pub fn apply(&mut self, c: &GoldCommand) {
        fn step(set: &mut BTreeSet<String>, add: &[String], del: &[String]) {
            set.extend(add.iter().cloned());
            for x in del {
                set.remove(x);
            }
        }
        step(&mut self.tokens, &c.tok_add, &c.tok_del);
        step(&mut self.term_kinds, &c.kind_add, &c.kind_del);
        step(&mut self.kinds, &c.akind_add, &c.akind_del);
        step(&mut self.categories, &c.cat_add, &c.cat_del);
    }
}

/// One gold file, read record by record.
pub struct GoldFile {
    /// The path of the `.jsonl` file.
    pub path: PathBuf,
    /// The file key (`Mathlib/…/X.lean`, `batteries/Batteries/….lean`).
    pub key: String,
    /// The header record.
    pub header: GoldHeader,
    lines: std::io::Lines<BufReader<std::fs::File>>,
    /// Bytes of the file.
    pub bytes: u64,
}

impl GoldFile {
    /// Opens a gold file and reads its header record.
    pub fn open(root: &Path, path: &Path) -> GoldFile {
        let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
        let mut lines = BufReader::with_capacity(1 << 16, file).lines();
        let first = lines
            .next()
            .unwrap_or_else(|| panic!("{}: empty", path.display()))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let header: GoldHeader = serde_json::from_str(&first)
            .unwrap_or_else(|e| panic!("{}: header: {e}", path.display()));
        let rel = path
            .strip_prefix(root)
            .unwrap_or_else(|_| panic!("{} is not below the gold root", path.display()));
        let key = format!(
            "{}.lean",
            rel.to_string_lossy()
                .trim_end_matches(".jsonl")
                .replace('\\', "/")
        );
        GoldFile {
            path: path.to_path_buf(),
            key,
            header,
            lines,
            bytes,
        }
    }

    /// The next command record.
    pub fn next_command(&mut self) -> Option<GoldCommand> {
        let line = self.lines.next()?;
        let line = line.unwrap_or_else(|e| panic!("{}: {e}", self.path.display()));
        Some(
            serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("{}: command record: {e}", self.path.display())),
        )
    }

    /// The file is a package file (its key does not start with `Mathlib/`, `Archive/` or
    /// `Counterexamples/`).
    pub fn is_package(&self) -> bool {
        !is_mathlib_key(&self.key)
    }
}

/// `true` for the keys of Mathlib, Archive and Counterexamples files.
pub fn is_mathlib_key(key: &str) -> bool {
    ["Mathlib/", "Archive/", "Counterexamples/"]
        .iter()
        .any(|p| key.starts_with(p))
}

/// Every gold file below `root` (directories starting with `_` excluded), sorted by path.
pub fn corpus_files(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .map(|e| e.expect("a directory entry").path())
            .collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            if name.as_deref().is_some_and(|n| n.starts_with('_')) {
                continue;
            }
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|x| x == "jsonl") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out
}
