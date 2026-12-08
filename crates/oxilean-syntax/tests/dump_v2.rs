//! A grammar dump of format 2 read through the record types of `oxilean_syntax::grammar`, and
//! checked against what format 2 promises.
//!
//! Runs only when `OXILEAN_GRAMMAR_ROOT` names the directory of a v2 dump (the one with
//! `core.jsonl`); otherwise the tests print `skipped: …` and pass. With the variable set, a
//! missing file of the `core` environment is a failure. `mathlib.*`, `local/` and the summary
//! tables are checked when they exist.
//!
//! What is checked, for every environment dump and every per-file dump:
//!
//! * every line reads into a [`Record`] and writes back to the same JSON (a `null` field counts
//!   as absent), so no field is misnamed or unknown to the reader;
//! * every header has `format` 2; the counts of an environment header equal its side files;
//! * no `expr` leaf is left in any tree, every `if` has its condition `on`, every `native` leaf
//!   with a computed id is numbered `<record>#0, #1, …` within its record, every `mapping` leaf
//!   names a `mapping` record, and no record nests deeper than 100 levels;
//! * every `parser` and `category` record of an environment dump has `reg_index`, and the
//!   registrations of one module have distinct indices;
//! * `<env>.consts.jsonl` holds only `const` records with one of the four parser types, of modules
//!   of the environment; `<env>.namespaces.jsonl` holds one `namespaces` record per module, in
//!   the order of `<env>.modules.txt`;
//! * `core` has the toolchain's whole grammar: the nine Lake kinds that format 1 lacked, and the
//!   literal parsers `Lean.Parser.Term.ident`, `str`, `num`;
//! * every `alias` record has its value;
//! * `mathlib` (when present) has no record of a module of `core`;
//! * (W9) every constant of `checks/ptyped-<env>.tsv` (every parser-typed constant of the
//!   environment) is a constructor, a primitive, or has a record.

#[path = "gold/table.rs"]
#[allow(dead_code)]
mod table;

use oxilean_syntax::grammar::{
    DefBody, ExprTree, Record, Tree, TsvTable, CATEGORIES_COLUMNS, OPAQUE_COLUMNS,
    PRIMITIVES_COLUMNS, TOKENS_COLUMNS,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use table::Gate;

const ENV_GRAMMAR_ROOT: &str = "OXILEAN_GRAMMAR_ROOT";

/// The deepest nesting a record may have (format 2).
const MAX_DEPTH: usize = 100;

/// The kinds of the toolchain that no format-1 record covered (Lake's DSL).
const LAKE_KINDS: [&str; 9] = [
    "Lake.dataTypeDecl",
    "Lake.facetDataDecl",
    "Lake.packageDataDecl",
    "Lake.moduleDataDecl",
    "Lake.libraryDataDecl",
    "Lake.customDataDecl",
    "Lake.familyDef",
    "Lake.builtinFacetCommand",
    "Lake.«term_=~_»",
];

/// The parser types of `const` records.
const PARSER_TYPES: [&str; 4] = [
    "Lean.Parser.Parser",
    "Lean.Parser.TrailingParser",
    "Lean.ParserDescr",
    "Lean.TrailingParserDescr",
];

fn grammar_root() -> Option<PathBuf> {
    match std::env::var_os(ENV_GRAMMAR_ROOT) {
        Some(root) if !root.is_empty() => Some(PathBuf::from(root)),
        _ => {
            eprintln!("skipped: {ENV_GRAMMAR_ROOT} is not set");
            None
        }
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// Removes every object field whose value is `null`.
fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, without_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

fn depth(value: &Value) -> usize {
    match value {
        Value::Object(map) => 1 + map.values().map(depth).max().unwrap_or(0),
        Value::Array(items) => 1 + items.iter().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// Reads a `.jsonl` file through `Record`: every line must round-trip and nest at most
/// [`MAX_DEPTH`] levels.
fn read_records(path: &Path) -> Vec<Record> {
    let text = read(path);
    let mut out = Vec::new();
    for (index, (line, record)) in text.lines().zip(Record::read_lines(&text)).enumerate() {
        let record = record.unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let original: Value = serde_json::from_str(line).expect("the line is JSON");
        assert!(
            depth(&original) <= MAX_DEPTH,
            "{}:{}: nests deeper than {MAX_DEPTH}",
            path.display(),
            index + 1
        );
        let written = serde_json::to_value(&record).expect("a record can be written");
        assert!(
            without_nulls(written.clone()) == without_nulls(original.clone()),
            "{}:{}: the record does not round-trip\n read: {original}\nwrote: {written}",
            path.display(),
            index + 1
        );
        out.push(record);
    }
    assert_eq!(
        out.len(),
        text.lines().count(),
        "{}: a line was skipped",
        path.display()
    );
    out
}

fn count_types(records: &[Record]) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for record in records {
        *counts.entry(record.type_name()).or_insert(0) += 1;
    }
    counts
}

/// What the leaves of the trees of one file say.
#[derive(Default, Debug)]
struct Leaves {
    /// `(record, id)` of every `native` leaf.
    natives: Vec<(String, String)>,
    /// names of `mapping` leaves.
    mappings: BTreeSet<String>,
    /// problems: `expr` leaves, `if` without `on`.
    problems: Vec<String>,
    /// leaves by node kind (`strs`, `int`, `char`, `nameAppend`, …).
    kinds: BTreeMap<&'static str, usize>,
}

impl Leaves {
    fn expr(&mut self, owner: &str, tree: &ExprTree) {
        let mut note = |kind: &'static str| *self.kinds.entry(kind).or_insert(0) += 1;
        match tree {
            ExprTree::Prim { args, .. }
            | ExprTree::Call { args, .. }
            | ExprTree::Opaque { args, .. } => {
                for arg in args {
                    self.expr(owner, arg);
                }
            }
            ExprTree::Apply { func, args } => {
                self.expr(owner, func);
                for arg in args {
                    self.expr(owner, arg);
                }
            }
            ExprTree::Lam { body, .. } => self.expr(owner, body),
            ExprTree::If {
                on,
                uses,
                then,
                otherwise,
                ..
            } => {
                note("if");
                match on {
                    Some(on) => self.expr(owner, on),
                    None => self.problems.push(format!("{owner}: `if` without `on`")),
                }
                for used in uses {
                    self.expr(owner, used);
                }
                self.expr(owner, then);
                self.expr(owner, otherwise);
            }
            ExprTree::NameAppend { args } | ExprTree::StrAppend { args } => {
                note(if matches!(tree, ExprTree::NameAppend { .. }) {
                    "nameAppend"
                } else {
                    "strAppend"
                });
                for arg in args {
                    self.expr(owner, arg);
                }
            }
            ExprTree::TrimAscii { arg } => {
                note("trimAscii");
                self.expr(owner, arg);
            }
            ExprTree::NameToString { arg, escape } => {
                note("nameToString");
                self.expr(owner, arg);
                self.expr(owner, escape);
            }
            ExprTree::StrList { args } => {
                note("strList");
                for arg in args {
                    self.expr(owner, arg);
                }
            }
            ExprTree::Strs { .. } => note("strs"),
            ExprTree::Int { .. } => note("int"),
            ExprTree::Char { .. } => note("char"),
            ExprTree::Mapping { name } => {
                note("mapping");
                self.mappings.insert(name.to_string());
            }
            ExprTree::Native { id, uses, .. } => {
                note("native");
                self.natives.push((owner.to_owned(), id.clone()));
                for used in uses {
                    self.expr(owner, used);
                }
            }
            ExprTree::Expr { pp, .. } => self
                .problems
                .push(format!("{owner}: `expr` leaf left in a v2 dump: {pp}")),
            ExprTree::Ref { .. }
            | ExprTree::Param { .. }
            | ExprTree::Var { .. }
            | ExprTree::Str { .. }
            | ExprTree::Nat { .. }
            | ExprTree::Name { .. }
            | ExprTree::Bool { .. }
            | ExprTree::OptStr { .. }
            | ExprTree::OptNat { .. } => {}
        }
    }

    fn record(&mut self, record: &Record) {
        match record {
            Record::Parser(parser) => {
                let owner = parser.decl.to_string();
                // description trees hold no data leaves
                if let Tree::Expr(tree) = &parser.tree {
                    self.expr(&owner, tree);
                }
            }
            Record::Def(def) => {
                let owner = def.name.to_string();
                if let Some(body) = &def.body {
                    self.expr(&owner, body);
                }
            }
            _ => {}
        }
    }

    /// The problems, plus every `<record>#k` id that is not numbered 0, 1, … within its record.
    fn check(&self) -> Vec<String> {
        let mut problems = self.problems.clone();
        let mut computed: HashMap<&str, Vec<u32>> = HashMap::new();
        for (owner, id) in &self.natives {
            if let Some((prefix, k)) = id.rsplit_once('#') {
                if prefix != owner {
                    problems.push(format!("{owner}: native id {id} names another record"));
                }
                match k.parse::<u32>() {
                    Ok(k) => computed.entry(owner).or_default().push(k),
                    Err(_) => problems.push(format!("{owner}: native id {id} is not numbered")),
                }
            } else if id.is_empty() {
                problems.push(format!("{owner}: native leaf without id"));
            }
        }
        for (owner, mut ks) in computed {
            // a parser registered in several categories repeats its record (and its ids)
            ks.sort_unstable();
            ks.dedup();
            let expected: Vec<u32> = (0..ks.len() as u32).collect();
            if ks != expected {
                problems.push(format!("{owner}: native ids {ks:?} are not 0..n"));
            }
        }
        problems
    }
}

/// The checks shared by every environment dump; returns the record counts and the modules.
struct EnvSummary {
    counts: BTreeMap<&'static str, usize>,
    modules: Vec<String>,
    leaves: Leaves,
    records: Vec<Record>,
    mapping_names: BTreeSet<String>,
}

fn check_environment(root: &Path, env: &str) -> EnvSummary {
    let file = |suffix: &str| root.join(format!("{env}.{suffix}"));
    let records = read_records(&file("jsonl"));
    let counts = count_types(&records);
    let Some(Record::Header(header)) = records.first() else {
        panic!("{env}: the first record is the header")
    };
    assert_eq!(counts.get("header"), Some(&1), "{env}: one header");
    assert_eq!(header.format_version(), 2, "{env}: format 2");
    assert_eq!(header.env.as_deref(), Some(env), "{env}: header env");
    for kind in ["alias", "const", "namespaces", "mapping"] {
        assert!(
            !counts.contains_key(kind),
            "{env}.jsonl holds {kind} records (they belong in side files)"
        );
    }

    // Side files against the header.
    let lines = |suffix: &str| read(&file(suffix)).lines().count();
    let modules: Vec<String> = read(&file("modules.txt"))
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(Some(modules.len()), header.modules.map(|n| n as usize));
    assert_eq!(
        Some(lines("tokens.txt")),
        header.token_count.map(|n| n as usize)
    );
    let stats = header
        .stats
        .as_ref()
        .expect("an environment header has stats");
    assert_eq!(Some(lines("defs.txt")), stats.defs.map(|n| n as usize));
    assert_eq!(counts.get("def").copied(), stats.defs.map(|n| n as usize));
    assert_eq!(
        counts.get("parser").copied(),
        stats.parsers.map(|n| n as usize)
    );
    assert_eq!(
        counts.get("category").copied(),
        header.categories.map(|n| n as usize)
    );
    assert_eq!(
        counts.get("root").copied().unwrap_or(0),
        header.roots.map(|n| n as usize).unwrap_or(0)
    );
    assert_eq!(
        stats.fallbacks.as_ref().map(|f| f.count),
        Some(0),
        "{env}: the tool met subterms outside the v2 vocabulary"
    );
    let aliases = read_records(&file("aliases.jsonl"));
    assert!(
        aliases
            .iter()
            .all(|r| matches!(r, Record::Alias(a) if a.value.is_some())),
        "{env}: every alias record has its value"
    );
    assert_eq!(Some(aliases.len()), header.aliases.map(|n| n as usize));
    let tokens =
        TsvTable::parse(&read(&file("tokens.tsv"))).expect("the token table of tokens.tsv");
    assert_eq!(tokens.columns, TOKENS_COLUMNS);
    assert_eq!(
        Some(tokens.rows.len()),
        header.token_count.map(|n| n as usize)
    );

    // reg_index on every registration, distinct within a module.
    let mut seen: BTreeSet<(String, bool, u32)> = BTreeSet::new();
    for record in &records {
        match record {
            Record::Parser(parser) => {
                let index = parser
                    .reg_index
                    .unwrap_or_else(|| panic!("{env}: {} has no reg_index", parser.decl));
                let builtin = parser.origin == "builtin";
                // a builtin parser registered in two categories has two registrations
                let key = (parser.reg_module.to_string(), builtin, index);
                assert!(
                    seen.insert(key.clone()),
                    "{env}: two registrations of {} at {key:?}",
                    parser.decl
                );
            }
            Record::Category(category) => {
                assert!(
                    category.reg_index.is_some(),
                    "{env}: category {} has no reg_index",
                    category.name
                );
            }
            _ => {}
        }
    }

    // consts: the four parser types, modules of the environment.
    let module_set: BTreeSet<&str> = modules.iter().map(String::as_str).collect();
    let consts = read_records(&file("consts.jsonl"));
    assert!(!consts.is_empty(), "{env}: no const records");
    for record in &consts {
        let Record::Const(constant) = record else {
            panic!("{env}.consts.jsonl: a {} record", record.type_name())
        };
        let ty = constant.ty.to_string();
        assert!(
            PARSER_TYPES.contains(&ty.as_str()),
            "{env}: const type {ty}"
        );
        assert!(
            module_set.contains(constant.module.to_string().as_str()),
            "{env}: const {} of a module outside the environment",
            constant.name
        );
    }

    // namespaces: one record per module, in module order.
    let position: HashMap<&str, usize> = modules
        .iter()
        .enumerate()
        .map(|(i, m)| (m.as_str(), i))
        .collect();
    let mut last: Option<usize> = None;
    for record in read_records(&file("namespaces.jsonl")) {
        let Record::Namespaces(namespaces) = record else {
            panic!("{env}.namespaces.jsonl: another record type")
        };
        let module = namespaces.module.to_string();
        let here = *position
            .get(module.as_str())
            .unwrap_or_else(|| panic!("{env}: namespaces of unknown module {module}"));
        assert!(
            last.is_none_or(|previous| previous < here),
            "{env}: namespaces records out of module order at {module}"
        );
        assert!(!namespaces.names.is_empty(), "{env}: empty record {module}");
        last = Some(here);
    }

    let mut mapping_names = BTreeSet::new();
    for record in read_records(&file("mappings.jsonl")) {
        let Record::Mapping(mapping) = record else {
            panic!("{env}.mappings.jsonl: another record type")
        };
        assert!(!mapping.to_special.is_empty() && !mapping.to_normal.is_empty());
        mapping_names.insert(mapping.name.to_string());
    }

    let mut leaves = Leaves::default();
    for record in &records {
        leaves.record(record);
    }
    let problems = leaves.check();
    assert!(problems.is_empty(), "{env}: {problems:#?}");
    EnvSummary {
        counts,
        modules,
        leaves,
        records,
        mapping_names,
    }
}

#[test]
fn core_is_the_whole_toolchain_in_format_2() {
    let Some(root) = grammar_root() else { return };
    let core = check_environment(&root, "core");
    assert!(
        core.modules.iter().any(|m| m == "Lake") && core.modules.iter().any(|m| m == "Lean"),
        "core imports Lean and Lake"
    );
    let decls: BTreeSet<String> = core
        .records
        .iter()
        .filter_map(|r| match r {
            Record::Parser(p) => Some(p.decl.to_string()),
            _ => None,
        })
        .collect();
    for kind in LAKE_KINDS.iter().chain(&[
        "Lean.Parser.Term.ident",
        "Lean.Parser.Term.str",
        "Lean.Parser.Term.num",
    ]) {
        assert!(decls.contains(*kind), "core has no parser record {kind}");
    }
    assert!(
        core.records.iter().any(
            |r| matches!(r, Record::Parser(p) if p.scope == oxilean_syntax::grammar::Scope::Scoped)
        ),
        "core has scoped registrations"
    );
    for name in &core.leaves.mappings {
        assert!(
            core.mapping_names.contains(name),
            "no mapping record {name}"
        );
    }
    eprintln!(
        "core: {:?}; leaves {:?}; {} native leaves",
        core.counts,
        core.leaves.kinds,
        core.leaves.natives.len()
    );
}

/// The copy of `core` shipped in `data/` (always checked, without `OXILEAN_GRAMMAR_ROOT`).
#[test]
fn shipped_core_is_format_2() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    if !data.join("core.jsonl").exists() {
        eprintln!("skipped: no shipped data in {}", data.display());
        return;
    }
    let manifest = read(&data.join("MANIFEST"));
    assert!(manifest.contains("format_version: 2"), "data/MANIFEST");
    let core = check_environment(&data, "core");
    assert!(core.counts.get("parser").is_some_and(|&n| n > 0));
}

#[test]
fn mathlib_has_no_toolchain_record() {
    let Some(root) = grammar_root() else { return };
    if !root.join("mathlib.jsonl").exists() {
        eprintln!("skipped: no mathlib.jsonl in {} yet", root.display());
        return;
    }
    let core_modules: BTreeSet<String> = read(&root.join("core.modules.txt"))
        .lines()
        .map(str::to_owned)
        .collect();
    let core_mappings: BTreeSet<String> = read_records(&root.join("core.mappings.jsonl"))
        .iter()
        .filter_map(|r| match r {
            Record::Mapping(m) => Some(m.name.to_string()),
            _ => None,
        })
        .collect();
    let mathlib = check_environment(&root, "mathlib");
    let toolchain = |module: &dyn std::fmt::Display| core_modules.contains(&module.to_string());
    for record in &mathlib.records {
        let offending = match record {
            Record::Parser(p) => toolchain(&p.reg_module) || toolchain(&p.module),
            Record::Def(d) => toolchain(&d.module),
            Record::Root(r) => toolchain(&r.module),
            Record::Category(c) => c.new_here && toolchain(&c.module),
            _ => false,
        };
        assert!(
            !offending,
            "mathlib.jsonl holds a toolchain record: {record:?}"
        );
    }
    for suffix in ["consts.jsonl", "namespaces.jsonl"] {
        for record in read_records(&root.join(format!("mathlib.{suffix}"))) {
            let module = match &record {
                Record::Const(c) => c.module.to_string(),
                Record::Namespaces(n) => n.module.to_string(),
                other => panic!("mathlib.{suffix}: a {} record", other.type_name()),
            };
            assert!(
                !core_modules.contains(&module),
                "mathlib.{suffix}: record of the toolchain module {module}"
            );
        }
    }
    for name in &mathlib.leaves.mappings {
        assert!(
            mathlib.mapping_names.contains(name) || core_mappings.contains(name),
            "no mapping record {name}"
        );
    }
    eprintln!(
        "mathlib: {:?}; leaves {:?}",
        mathlib.counts, mathlib.leaves.kinds
    );
}

fn jsonl_files_below(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("cannot list {}: {error}", dir.display()));
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            jsonl_files_below(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "jsonl") {
            out.push(path);
        }
    }
}

#[test]
fn per_file_dumps_are_format_2() {
    let Some(root) = grammar_root() else { return };
    let local = root.join("local");
    if !local.is_dir() {
        eprintln!("skipped: no local/ in {} yet", root.display());
        return;
    }
    let mut files = Vec::new();
    jsonl_files_below(&local, &mut files);
    files.sort();
    let mut total: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut leaves = Leaves::default();
    for file in &files {
        let records = read_records(file);
        let Some(Record::Header(header)) = records.first() else {
            panic!("{}: the first record is the header", file.display())
        };
        assert_eq!(header.format_version(), 2, "{}: format 2", file.display());
        assert!(
            header.file.is_some(),
            "{}: a per-file header",
            file.display()
        );
        let counts = count_types(&records);
        assert_eq!(counts.get("header"), Some(&1), "{}", file.display());
        if let Some(stats) = &header.stats {
            assert_eq!(
                counts.get("parser").copied().unwrap_or(0),
                stats.parsers.unwrap_or(0) as usize,
                "{}: header parser count",
                file.display()
            );
            assert!(
                stats.fallbacks.as_ref().is_none_or(|f| f.count == 0),
                "{}: subterms outside the v2 vocabulary",
                file.display()
            );
        }
        for record in &records {
            if let Record::Parser(parser) = record {
                assert!(
                    parser.scope == oxilean_syntax::grammar::Scope::Local
                        || parser.reg_index.is_some(),
                    "{}: {} has no reg_index",
                    file.display(),
                    parser.decl
                );
            }
            leaves.record(record);
        }
        for (kind, count) in counts {
            *total.entry(kind).or_insert(0) += count;
        }
    }
    let problems = leaves.check();
    assert!(problems.is_empty(), "local/: {problems:#?}");
    eprintln!("per-file dumps: {} files, {total:?}", files.len());
}

#[test]
fn summary_tables_load() {
    let Some(root) = grammar_root() else { return };
    for (file, columns) in [
        ("primitives.tsv", PRIMITIVES_COLUMNS),
        ("opaque.tsv", OPAQUE_COLUMNS),
        ("categories.tsv", CATEGORIES_COLUMNS),
    ] {
        let path = root.join(file);
        if !path.exists() {
            eprintln!("skipped: no {file} in {} yet", root.display());
            continue;
        }
        let table = TsvTable::parse(&read(&path)).unwrap_or_else(|error| panic!("{file}: {error}"));
        assert_eq!(table.columns, columns, "{file}");
        assert!(!table.rows.is_empty(), "{file}");
    }
}

/// The names of the constants with a definition in the environment dump `env` (`core.jsonl`,
/// `mathlib.jsonl`): `parser` records by declaration, `def` records other than `missing` and
/// `not-a-parser`.
fn defined_constants(root: &Path, env: &str) -> BTreeSet<String> {
    read_records(&root.join(format!("{env}.jsonl")))
        .iter()
        .filter_map(|r| match r {
            Record::Parser(p) => Some(p.decl.to_string()),
            Record::Def(d) if !matches!(d.body(), DefBody::Unavailable) => Some(d.name.to_string()),
            _ => None,
        })
        .collect()
}

/// **W9 (D1): every parser-typed constant has a definition.** `checks/ptyped-<env>.tsv` (written
/// by `grammardump ptyped`) lists every constant of the environment whose type is `Parser`,
/// `TrailingParser`, `ParserDescr`, `TrailingParserDescr` or a function type ending in one of
/// them. Each must be a constructor (class `ctor`: the description vocabulary and
/// `Parser.mk`), a primitive of `primitives.tsv`, or have a record in `defined` (the dump of the
/// environment and of the environments below it). Returns the rows that are none of these, and
/// the number of rows read.
fn constants_without_definition(
    table: &str,
    defined: &BTreeSet<String>,
    primitives: &BTreeSet<String>,
) -> (Vec<String>, usize) {
    let mut missing = Vec::new();
    let mut rows = 0;
    for line in table.lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.first() == Some(&"COUNTS") || fields.len() < 5 {
            continue;
        }
        rows += 1;
        let (name, class) = (fields[0], fields[4]);
        if class == "ctor" || primitives.contains(name) || defined.contains(name) {
            continue;
        }
        missing.push(format!("{name} ({class}, {})", fields[1]));
    }
    (missing, rows)
}

/// The tables of the check: (ptyped table, defined names, primitives), `None` when the dump has
/// no `checks/ptyped-<env>.tsv`.
fn ptyped_inputs(root: &Path, env: &str) -> Option<(String, BTreeSet<String>, BTreeSet<String>)> {
    let table = root.join("checks").join(format!("ptyped-{env}.tsv"));
    if !table.exists() {
        eprintln!("skipped: no {}", table.display());
        return None;
    }
    let mut defined = defined_constants(root, "core");
    if env != "core" {
        defined.extend(defined_constants(root, env));
    }
    let primitives = TsvTable::parse(&read(&root.join("primitives.tsv")))
        .unwrap_or_else(|error| panic!("primitives.tsv: {error}"));
    let name_col = primitives.column("primitive").expect("column primitive");
    let primitives = primitives
        .rows
        .iter()
        .map(|row| row[name_col].clone())
        .collect();
    Some((read(&table), defined, primitives))
}

/// The gate of the check (W9): for each environment, the rows of its check table and the rows
/// without a definition. `plant` removes the record of `Lean.Parser.Term.matchAltExpr` (the
/// constant W9 was about) from `core`'s definitions.
fn ptyped_gate(root: &Path, name: &str, plant: bool) -> Gate {
    let out = std::env::var_os("OXILEAN_SYNTAX_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("w9-dump-v2");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    let mut gate = Gate::start(&out, name);
    // Rows of `checks/ptyped-*.tsv` (w9-data): core 1,947, Mathlib 2,705.
    for (env, expected_rows) in [("core", 1_947), ("mathlib", 2_705)] {
        let Some((table, mut defined, primitives)) = ptyped_inputs(root, env) else {
            assert_ne!(env, "core", "the core check table is part of the dump");
            continue;
        };
        if plant && env == "core" {
            assert!(defined.remove("Lean.Parser.Term.matchAltExpr"));
        }
        let (missing, rows) = constants_without_definition(&table, &defined, &primitives);
        for m in &missing {
            gate.sample(format!("{env}: {m}"));
        }
        gate.expect(
            &format!("{env}: rows of checks/ptyped-{env}.tsv"),
            expected_rows,
            rows as u64,
        );
        gate.expect(
            &format!("{env}: parser-typed constants without a definition"),
            0,
            missing.len() as u64,
        );
    }
    gate
}

#[test]
fn every_parser_typed_constant_has_a_definition() {
    let Some(root) = grammar_root() else { return };
    ptyped_gate(&root, "gate-ptyped-definitions", false).finish();
}

/// Planted fault: without the record of `Lean.Parser.Term.matchAltExpr`, the gate breaks exactly
/// the count of `core`'s constants without a definition (the sample names the constant).
#[test]
fn planted_missing_definition_is_caught() {
    let Some(root) = grammar_root() else { return };
    ptyped_gate(&root, "fault-ptyped-no-matchaltexpr", true)
        .assert_caught(&["core: parser-typed constants without a definition"]);
}
