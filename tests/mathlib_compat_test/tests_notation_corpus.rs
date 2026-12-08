//! Corpus tests of the notation-command collector (ignored; they need a
//! Mathlib4 checkout).
//!
//! - [`test_notation_cmds_match_inventory`] compares the command finder and
//!   the scope tracking with the inventory written by the Python model
//!   (`mathlib-notations.tsv` and its `.opens.json`), row by row, and prints
//!   every difference with its class.
//! - [`test_notation_statistics`] prints the statistics of the query over
//!   every declaration the harness extracts.
//!
//! Environment variables:
//!
//! - `MATHLIB4_ROOT` (or `.env.mathlib`): the `Mathlib/` directory of the
//!   checkout, as for the summary test; the checkout is its parent.
//! - `NOTATION_TSV`: the inventory TSV; `NOTATION_OPENS`: its opens JSON
//!   (default: the TSV's name followed by `.opens.json`).
//! - `NOTATION_DEPS`: the directory of the dependencies' sources (one
//!   package directory each); without it, imports of dependencies count as
//!   external.
//! - `NOTATION_DEPS_TSV`: the inventory of the dependencies (`deps-all.tsv`);
//!   with it, the rows of the dependencies are compared too.
//! - `NOTATION_DIFF_OUT`: a file the comparison writes every difference to.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::extract::extract_decls;
use super::notation_cmds::{atoms, blank_source, file_commands, AttrKind, CmdKind};
use super::notation_env::{parallel_map, NotationIndex};
use super::notation_scopes::{track_scopes, NoNamespaces, NotationCmd, ResolutionStats};
use super::test_infra::mathlib4_root;
use super::tests_tools::env_path;

/// The checkout (parent of `MATHLIB4_ROOT`), or `None` with a skip message.
fn checkout() -> Option<PathBuf> {
    let Some(root) = mathlib4_root() else {
        println!("[SKIP] MATHLIB4_ROOT is not set and .env.mathlib does not name a checkout");
        return None;
    };
    let root = PathBuf::from(root);
    if !root.is_dir() {
        println!("[SKIP] Mathlib4 not found at {}", root.display());
        return None;
    }
    Some(root.parent().map(Path::to_path_buf).unwrap_or(root))
}

/// One row of the inventory.
#[derive(Clone, Debug)]
struct PyRow {
    file: String,
    line: usize,
    attr_kind: String,
    namespace: String,
    scope_ns: String,
    kind: String,
    text: String,
}

/// The rows of an inventory TSV (columns found by name in the header).
fn read_inventory(text: &str) -> Vec<PyRow> {
    let mut lines = text.lines();
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let columns: HashMap<&str, usize> = header
        .split('\t')
        .enumerate()
        .map(|(i, c)| (c, i))
        .collect();
    let field = |fields: &[&str], name: &str| -> String {
        columns
            .get(name)
            .and_then(|&i| fields.get(i))
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    lines
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let fields: Vec<&str> = l.split('\t').collect();
            PyRow {
                file: field(&fields, "file"),
                line: field(&fields, "line").parse().unwrap_or(0),
                attr_kind: field(&fields, "attr_kind"),
                namespace: field(&fields, "namespace"),
                scope_ns: field(&fields, "scope_ns"),
                kind: field(&fields, "kind"),
                text: field(&fields, "text"),
            }
        })
        .collect()
}

/// A JSON string starting at `chars[*i]` (the opening quote); moves `i`
/// past it.
fn json_string(chars: &[char], i: &mut usize) -> String {
    let mut out = String::new();
    *i += 1;
    while *i < chars.len() {
        let c = chars[*i];
        *i += 1;
        match c {
            '"' => break,
            '\\' => {
                let e = chars.get(*i).copied().unwrap_or('\\');
                *i += 1;
                match e {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'u' => {
                        let hex: String = chars.iter().skip(*i).take(4).collect();
                        *i += 4;
                        if let Some(ch) =
                            u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                        {
                            out.push(ch);
                        }
                    }
                    other => out.push(other),
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// The opens JSON: an object mapping file names to arrays of strings.
fn read_opens(text: &str) -> BTreeMap<String, BTreeSet<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = BTreeMap::new();
    let mut i = 0usize;
    let mut key: Option<String> = None;
    let mut values: Option<BTreeSet<String>> = None;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                let s = json_string(&chars, &mut i);
                match values.as_mut() {
                    Some(v) => {
                        v.insert(s);
                    }
                    None => key = Some(s),
                }
                continue;
            }
            '[' => values = Some(BTreeSet::new()),
            ']' => {
                if let (Some(k), Some(v)) = (key.take(), values.take()) {
                    out.insert(k, v);
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Whether `key` names a file of the corpus (not of a dependency).
fn is_corpus_key(key: &str) -> bool {
    ["Mathlib/", "Archive/", "Counterexamples/"]
        .iter()
        .any(|p| key.starts_with(p))
        || matches!(
            key,
            "Mathlib.lean" | "Archive.lean" | "Counterexamples.lean"
        )
}

/// `s` without white space.
fn no_space(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The notation commands of the index that the inventory lists (no
/// `macro_rules` / `elab_rules`), keyed by file and keyword line.
fn rust_rows(index: &NotationIndex) -> BTreeMap<(String, usize), Vec<&NotationCmd>> {
    let mut rows: BTreeMap<(String, usize), Vec<&NotationCmd>> = BTreeMap::new();
    for (file, scopes) in index.graph.files.iter().zip(&index.scopes) {
        for cmd in &scopes.notations {
            if cmd.kind.adds_syntax() {
                rows.entry((file.key.clone(), cmd.line))
                    .or_default()
                    .push(cmd);
            }
        }
    }
    rows
}

/// Compare one matched pair; returns the classes of its differences.
fn compare_pair(py: &PyRow, rs: &NotationCmd) -> Vec<&'static str> {
    let mut classes = Vec::new();
    if py.kind != rs.kind.keyword() {
        classes.push("kind");
    }
    if py.attr_kind != rs.attr_kind.name() {
        classes.push("attr_kind");
    }
    if py.namespace != rs.namespace {
        classes.push("namespace");
    }
    if py.scope_ns != rs.scope_ns {
        classes.push("scope_ns");
    }
    let py_text = no_space(&py.text);
    let rs_text = no_space(&rs.text);
    if rs.generated_by.is_some() {
        if !py_text.contains(&no_space(&rs.text[..rs.text.find("=>").unwrap_or(0)])) {
            classes.push("text(generated)");
        } else {
            classes.push("generated-rhs");
        }
    } else if !py_text.ends_with(&rs_text) {
        classes.push("text");
    } else {
        let py_prefix = &py_text[..py_text.len() - rs_text.len()];
        if py_prefix != no_space(&rs.prefix_text) {
            classes.push("prefix");
        }
    }
    classes
}

/// Compare the finder with the inventory and print every difference.
#[test]
#[ignore]
fn test_notation_cmds_match_inventory() {
    let Some(checkout) = checkout() else {
        return;
    };
    let Some(tsv) = env_path("NOTATION_TSV") else {
        println!("[SKIP] set NOTATION_TSV to the inventory's mathlib-notations.tsv");
        return;
    };
    let tsv_text = std::fs::read_to_string(&tsv)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", tsv.display()));
    let opens_path = env_path("NOTATION_OPENS")
        .unwrap_or_else(|| PathBuf::from(format!("{}.opens.json", tsv.display())));
    let opens_text = std::fs::read_to_string(&opens_path).unwrap_or_default();
    let deps = env_path("NOTATION_DEPS");
    let index = NotationIndex::load_corpus(&checkout, deps.as_deref());
    let mut py_rows = read_inventory(&tsv_text);
    let deps_tsv = env_path("NOTATION_DEPS_TSV");
    if let Some(path) = &deps_tsv {
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        py_rows.extend(read_inventory(&text));
    }
    // Rows of a dependency are compared only when its inventory was given.
    let in_scope = |file: &str| is_corpus_key(file) || deps_tsv.is_some();
    let rs_rows = rust_rows(&index);
    let mut py_by_key: BTreeMap<(String, usize), Vec<&PyRow>> = BTreeMap::new();
    for row in &py_rows {
        py_by_key
            .entry((row.file.clone(), row.line))
            .or_default()
            .push(row);
    }
    let mut out = String::new();
    let mut classes: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut matched = 0usize;
    let keys: BTreeSet<&(String, usize)> = py_by_key
        .keys()
        .chain(rs_rows.keys())
        .filter(|k| in_scope(&k.0))
        .collect();
    for key in keys {
        let py = py_by_key.get(key).cloned().unwrap_or_default();
        let rs = rs_rows.get(key).cloned().unwrap_or_default();
        let pairs = py.len().min(rs.len());
        for k in 0..pairs {
            let diff = compare_pair(py[k], rs[k]);
            if diff.is_empty() {
                matched += 1;
                continue;
            }
            for class in &diff {
                *classes.entry(class).or_insert(0) += 1;
            }
            let _ = writeln!(
                out,
                "DIFF [{}] {}:{}\n  py: {} | ns={} | scope={} | {}\n  rs: {} | ns={} | scope={} | {} {}",
                diff.join(","),
                key.0,
                key.1,
                py[k].attr_kind,
                py[k].namespace,
                py[k].scope_ns,
                py[k].text,
                rs[k].attr_kind.name(),
                rs[k].namespace,
                rs[k].scope_ns,
                rs[k].prefix_text,
                rs[k].text
            );
        }
        for row in py.iter().skip(pairs) {
            *classes.entry("only-python").or_insert(0) += 1;
            let _ = writeln!(
                out,
                "ONLY-PY {}:{} | {} | ns={} | {}",
                key.0, key.1, row.attr_kind, row.namespace, row.text
            );
        }
        for cmd in rs.iter().skip(pairs) {
            *classes.entry("only-rust").or_insert(0) += 1;
            let _ = writeln!(
                out,
                "ONLY-RS {}:{} | {} | ns={} | scope={} | {} {}",
                key.0,
                key.1,
                cmd.attr_kind.name(),
                cmd.namespace,
                cmd.scope_ns,
                cmd.prefix_text,
                cmd.text
            );
        }
    }
    // The opens JSON.
    let py_opens = read_opens(&opens_text);
    let mut open_diffs = 0usize;
    let mut open_files = 0usize;
    for (key, py_set) in &py_opens {
        let Some(file) = index.file_index(key) else {
            let _ = writeln!(out, "OPENS-NO-FILE {key}");
            open_diffs += 1;
            continue;
        };
        let rs_set = &index.scopes[file].opens;
        let only_py: Vec<&String> = py_set.difference(rs_set).collect();
        let only_rs: Vec<&String> = rs_set.difference(py_set).collect();
        if !only_py.is_empty() || !only_rs.is_empty() {
            open_files += 1;
            open_diffs += only_py.len() + only_rs.len();
            let _ = writeln!(
                out,
                "OPENS {key}\n  only py: {only_py:?}\n  only rs: {only_rs:?}"
            );
        }
    }
    println!("{out}");
    println!("========================================");
    println!(
        "Inventory rows: {}   Rust rows: {}",
        py_rows.len(),
        rs_rows.values().map(Vec::len).sum::<usize>()
    );
    println!("Matching rows (all fields equal): {matched}");
    for (class, count) in &classes {
        println!("  {class:<18} {count}");
    }
    println!(
        "Opens JSON: {} files, {open_files} files differ, {open_diffs} names differ",
        py_opens.len()
    );
    if let Some(path) = env_path("NOTATION_DIFF_OUT") {
        if let Err(e) = std::fs::write(&path, &out) {
            println!("cannot write {}: {e}", path.display());
        }
    }
}

/// `values` sorted: (min, median, mean, max).
fn summary(values: &mut [usize]) -> (usize, usize, f64, usize) {
    if values.is_empty() {
        return (0, 0, 0.0, 0);
    }
    values.sort_unstable();
    let sum: usize = values.iter().sum();
    (
        values[0],
        values[values.len() / 2],
        sum as f64 / values.len() as f64,
        values[values.len() - 1],
    )
}

/// Upper bounds (inclusive) of the histogram buckets.
const BUCKETS: [usize; 11] = [0, 9, 49, 99, 199, 499, 999, 1499, 1999, 2999, usize::MAX];

/// Statistics of the query over the whole corpus.
#[test]
#[ignore]
fn test_notation_statistics() {
    let Some(checkout) = checkout() else {
        return;
    };
    let deps = env_path("NOTATION_DEPS");
    let index = NotationIndex::load_corpus(&checkout, deps.as_deref());
    let graph = &index.graph;
    let is_corpus = |i: usize| is_corpus_key(&graph.files[i].key);
    let corpus_ids: Vec<usize> = (0..graph.files.len()).filter(|&i| is_corpus(i)).collect();
    println!(
        "Files: {} ({} corpus, {} dependencies), unreadable: {}",
        graph.files.len(),
        corpus_ids.len(),
        graph.files.len() - corpus_ids.len(),
        index.unreadable.len()
    );

    // Commands by kind and attribute kind.
    let mut by_kind: BTreeMap<(bool, CmdKind, AttrKind), usize> = BTreeMap::new();
    for (i, scopes) in index.scopes.iter().enumerate() {
        for cmd in &scopes.notations {
            *by_kind
                .entry((is_corpus(i), cmd.kind, cmd.attr_kind))
                .or_insert(0) += 1;
        }
    }
    for corpus in [true, false] {
        println!(
            "\nCommands of the {} by kind (global / scoped / local):",
            if corpus { "corpus" } else { "dependencies" }
        );
        let mut totals = [0usize; 3];
        for kind in CmdKind::ALL {
            let counts: Vec<usize> = [AttrKind::Global, AttrKind::Scoped, AttrKind::Local]
                .iter()
                .map(|a| by_kind.get(&(corpus, kind, *a)).copied().unwrap_or(0))
                .collect();
            if counts.iter().sum::<usize>() > 0 {
                println!(
                    "  {:<20} {:>6} {:>6} {:>6}",
                    kind.keyword(),
                    counts[0],
                    counts[1],
                    counts[2]
                );
                for (t, c) in totals.iter_mut().zip(&counts) {
                    *t += c;
                }
            }
        }
        println!(
            "  {:<20} {:>6} {:>6} {:>6}",
            "total", totals[0], totals[1], totals[2]
        );
    }

    // Imports.
    let mut external: BTreeMap<String, usize> = BTreeMap::new();
    for ext in &graph.external {
        for m in ext {
            let top = m.split('.').next().unwrap_or("").to_string();
            *external.entry(top).or_insert(0) += 1;
        }
    }
    println!("\nImports naming no file of the tree, by first component: {external:?}");
    println!(
        "Cycle edges: {}, duplicate modules: {}",
        graph.cycle_edges, graph.duplicate_modules
    );
    let mut pairs_lean = 0usize;
    let mut pairs_transitive = 0usize;
    for &i in &corpus_ids {
        pairs_lean += graph.visible(i).map_or(0, |s| s.count());
        pairs_transitive += graph.transitive(i).map_or(0, |s| s.count());
    }
    println!("(file, imported file) pairs: Lean's rule {pairs_lean}, every import transitive {pairs_transitive}");

    // Every global command of the tree ("everything is global everywhere":
    // every global, syntax-adding command of every file of the corpus and of
    // the dependencies, whatever the imports).
    let all_global: Vec<(usize, &NotationCmd)> = index
        .scopes
        .iter()
        .enumerate()
        .flat_map(|(i, s)| s.notations.iter().map(move |n| (i, n)))
        .filter(|(_, n)| n.attr_kind == AttrKind::Global && n.kind.adds_syntax())
        .collect();
    let all_atoms: BTreeSet<String> = all_global
        .iter()
        .flat_map(|(_, n)| atoms(n.kind, &n.text))
        .collect();
    println!(
        "Global syntax-adding commands of the tree: {}, distinct atoms: {}",
        all_global.len(),
        all_atoms.len()
    );

    // Scoped namespaces, for the effect of the `open` resolution.
    let scoped_ns: BTreeSet<&str> = index
        .scopes
        .iter()
        .flat_map(|s| s.notations.iter())
        .filter(|n| n.attr_kind == AttrKind::Scoped)
        .map(|n| n.scope_ns.as_str())
        .collect();
    // The same files tracked with every `open` name taken as written.
    let literal: Vec<Option<super::notation_scopes::FileScopes>> =
        parallel_map(&corpus_ids, |&i| {
            let text = std::fs::read_to_string(&graph.files[i].path).ok()?;
            Some(track_scopes(&file_commands(&text), &NoNamespaces))
        });

    let mut resolution = ResolutionStats::default();
    let mut counts: Vec<usize> = Vec::new();
    let mut syntax_counts: Vec<usize> = Vec::new();
    let mut lacking = 0usize;
    let mut missing_counts: Vec<usize> = Vec::new();
    let mut decls_transitive_differs = 0usize;
    let mut decls_resolution_matters = 0usize;
    let mut removed_atoms: Vec<usize> = Vec::new();
    let mut histogram = [0usize; BUCKETS.len()];
    for (k, &i) in corpus_ids.iter().enumerate() {
        let scopes = &index.scopes[i];
        resolution.add(&scopes.resolution);
        let Ok(text) = std::fs::read_to_string(&graph.files[i].path) else {
            continue;
        };
        let decls = extract_decls(&text);
        let env = index.file_env(i);
        let own_global: Vec<&NotationCmd> = scopes
            .notations
            .iter()
            .filter(|n| n.attr_kind == AttrKind::Global && n.kind.adds_syntax())
            .collect();
        let imported_global_syntax = env
            .imported_global
            .iter()
            .filter(|r| index.cmd(**r).is_some_and(|n| n.kind.adds_syntax()))
            .count();
        // Under the inventory's model (every import transitive).
        let transitive_global = graph.transitive(i).map_or(0, |t| {
            t.iter()
                .map(|f| {
                    index.scopes[f]
                        .notations
                        .iter()
                        .filter(|n| n.attr_kind == AttrKind::Global && n.kind.adds_syntax())
                        .count()
                })
                .sum()
        });
        if !decls.is_empty() {
            let mut seen: BTreeSet<String> = env
                .imported_global
                .iter()
                .filter_map(|r| index.cmd(*r))
                .flat_map(|n| atoms(n.kind, &n.text))
                .collect();
            seen.extend(own_global.iter().flat_map(|n| atoms(n.kind, &n.text)));
            removed_atoms.push(all_atoms.difference(&seen).count());
        }
        for decl in &decls {
            let effect = env.at_line(decl.line);
            let n = effect.len();
            counts.push(n);
            let bucket = BUCKETS
                .iter()
                .position(|&b| n <= b)
                .unwrap_or(BUCKETS.len() - 1);
            histogram[bucket] += 1;
            let syntax = effect
                .ordered(&index)
                .iter()
                .filter(|r| index.cmd(**r).is_some_and(|c| c.kind.adds_syntax()))
                .count();
            syntax_counts.push(syntax);
            let scope = scopes.scope_at(decl.line);
            let own_global_before = scope
                .command
                .map_or(0, |c| own_global.iter().filter(|g| g.command < c).count());
            let seen_global = imported_global_syntax + own_global_before;
            if seen_global < all_global.len() {
                lacking += 1;
            }
            missing_counts.push(all_global.len().saturating_sub(seen_global));
            if transitive_global != imported_global_syntax {
                decls_transitive_differs += 1;
            }
            if let Some(Some(lit)) = literal.get(k) {
                let lean: BTreeSet<String> = scope
                    .active()
                    .into_iter()
                    .filter(|a| scoped_ns.contains(a.as_str()))
                    .collect();
                let written: BTreeSet<String> = lit
                    .scope_at(decl.line)
                    .active()
                    .into_iter()
                    .filter(|a| scoped_ns.contains(a.as_str()))
                    .collect();
                if lean != written {
                    decls_resolution_matters += 1;
                }
            }
        }
    }
    let total = counts.len();
    let (min, median, mean, max) = summary(&mut counts);
    let (smin, smedian, smean, smax) = summary(&mut syntax_counts);
    println!("\nDeclarations: {total}");
    println!("Notation commands in effect per declaration: min {min}, median {median}, mean {mean:.1}, max {max}");
    println!("  syntax-adding only (no macro_rules / elab_rules): min {smin}, median {smedian}, mean {smean:.1}, max {smax}");
    let mut low = 0usize;
    for (bucket, count) in BUCKETS.iter().zip(&histogram) {
        let label = if *bucket == usize::MAX {
            format!("{low}+")
        } else {
            format!("{low}..={bucket}")
        };
        println!("  {label:>12} {count:>8}");
        low = bucket.saturating_add(1);
    }
    println!("Declarations that see fewer global commands than \"everything global everywhere\": {lacking} of {total}");
    let (mmin, mmedian, mmean, mmax) = summary(&mut missing_counts);
    println!("  global commands that model adds per declaration: min {mmin}, median {mmedian}, mean {mmean:.1}, max {mmax}");
    let (amin, amedian, amean, amax) = summary(&mut removed_atoms);
    println!("Distinct atoms that model gives a file and its imports do not (files with declarations): min {amin}, median {amedian}, mean {amean:.1}, max {amax}");
    println!("Declarations whose imported global commands differ between Lean's import rule and \"every import transitive\": {decls_transitive_differs}");
    println!("Declarations whose activated scoped namespaces differ between Lean's `open` resolution and \"as written\": {decls_resolution_matters}");
    println!("Resolution of `open` names: {resolution:?}");
    println!("Namespaces known to the oracle: {}", index.namespaces.len());
}

/// Namespaces named by an `open … in` that starts at byte `at` of `line`:
/// the names after `open` (and `scoped`) up to `in`, the first one only for
/// `hiding`, `renaming` and `(…)` forms. Empty when `in` is not on the line.
fn inner_open_names(line: &str, at: usize) -> Vec<String> {
    let rest = line.get(at + "open".len()..).unwrap_or("");
    let words: Vec<&str> = rest.split_whitespace().collect();
    let Some(end) = words.iter().position(|w| *w == "in") else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for word in &words[..end] {
        match *word {
            "scoped" => {}
            "hiding" | "renaming" => break,
            w if w.starts_with('(') => break,
            w => names.push(w.trim_start_matches("_root_.").to_string()),
        }
    }
    names
}

/// Commands whose start line is indented, the sum of unmatched `end`s, and
/// the declarations that activate a namespace with scoped commands through
/// an `open … in` inside their own body (a term or tactic `open … in`,
/// which the command-level scope tracking does not see).
#[test]
#[ignore]
fn test_notation_command_starts() {
    let Some(checkout) = checkout() else {
        return;
    };
    let deps = env_path("NOTATION_DEPS");
    let index = NotationIndex::load_corpus(&checkout, deps.as_deref());
    let graph = &index.graph;
    let unmatched: usize = index.scopes.iter().map(|s| s.unmatched_ends).sum();
    let unmatched_files: Vec<&str> = index
        .scopes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.unmatched_ends > 0)
        .map(|(i, _)| graph.files[i].key.as_str())
        .collect();
    println!("Unmatched `end`s: {unmatched} in {unmatched_files:?}");
    let scoped_ns: BTreeSet<&str> = index
        .scopes
        .iter()
        .flat_map(|s| s.notations.iter())
        .filter(|n| n.attr_kind == AttrKind::Scoped)
        .map(|n| n.scope_ns.as_str())
        .collect();
    let ids: Vec<usize> = (0..graph.files.len()).collect();
    // Per file: indented starts, then (declarations, affected declarations,
    // namespaces activated inside a declaration).
    type FileResult = (Vec<String>, usize, usize, BTreeSet<String>);
    let results: Vec<FileResult> = parallel_map(&ids, |&i| {
        let mut out: FileResult = (Vec::new(), 0, 0, BTreeSet::new());
        let Ok(text) = std::fs::read_to_string(&graph.files[i].path) else {
            return out;
        };
        let key = &graph.files[i].key;
        let original: Vec<&str> = text.lines().collect();
        let commands = file_commands(&text);
        for cmd in &commands.commands {
            if let Some(line) = original.get(cmd.start) {
                if line.starts_with(char::is_whitespace) {
                    let shown: String = line.trim().chars().take(70).collect();
                    out.0.push(format!("{key}:{} {shown}", cmd.start + 1));
                }
            }
        }
        if !is_corpus_key(key) {
            return out;
        }
        let blanked = blank_source(&text);
        let lines: Vec<&str> = blanked.text.lines().collect();
        let mut affected: BTreeSet<usize> = BTreeSet::new();
        for (l, line) in lines.iter().enumerate() {
            let Some(c) = commands.command_at(l) else {
                continue;
            };
            let head = &commands.commands[c].head;
            if head.keyword.is_empty() || l < head.keyword_line {
                continue;
            }
            let keyword_at = if l == head.keyword_line {
                line.find(head.keyword.as_str()).unwrap_or(0)
            } else {
                0
            };
            let namespace = index.scopes[i].scope_at(l + 1).state.namespace.clone();
            let mut from = 0usize;
            while let Some(found) = line.get(from..).and_then(|r| r.find("open ")) {
                let at = from + found;
                from = at + 1;
                let word_start = at == 0
                    || !line[..at]
                        .chars()
                        .next_back()
                        .is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '.');
                if !word_start || (l == head.keyword_line && at < keyword_at) {
                    continue;
                }
                for name in inner_open_names(line, at) {
                    let mut candidates = vec![name.clone()];
                    let mut prefix = String::new();
                    for part in namespace.split('.').filter(|p| !p.is_empty()) {
                        if !prefix.is_empty() {
                            prefix.push('.');
                        }
                        prefix.push_str(part);
                        candidates.push(format!("{prefix}.{name}"));
                    }
                    for candidate in candidates {
                        if scoped_ns.contains(candidate.as_str()) {
                            affected.insert(c);
                            out.3.insert(candidate);
                        }
                    }
                }
            }
        }
        for decl in extract_decls(&text) {
            out.1 += 1;
            if commands
                .command_at(decl.line.saturating_sub(1))
                .is_some_and(|c| affected.contains(&c))
            {
                out.2 += 1;
            }
        }
        out
    });
    let indented: Vec<&String> = results.iter().flat_map(|r| r.0.iter()).collect();
    println!("Commands starting on an indented line: {}", indented.len());
    for line in &indented {
        println!("  {line}");
    }
    let decls: usize = results.iter().map(|r| r.1).sum();
    let affected: usize = results.iter().map(|r| r.2).sum();
    let names: BTreeSet<&String> = results.iter().flat_map(|r| r.3.iter()).collect();
    println!(
        "Declarations with an inner `open … in` of a namespace that has scoped commands: {affected} of {decls}"
    );
    println!("  namespaces: {names:?}");
}
