//! The toolchain grammar compiled into the library (`grammar::embedded`): it loads through the
//! grammar loader, its record counts are those `data/MANIFEST` states, and the embedded texts are
//! the files of `data/` byte for byte.
//!
//! The builtin token table (`data/core.builtin-tokens.txt`, the table `parseHeader` starts from;
//! W9 instrument 2, K4) is what real Lean prints for `getTokenTable (← mkEmptyEnvironment)`
//! (`tests/fixtures/builtin_tokens.out`, rerun with `OXILEAN_LEAN_BIN`) and equals the tokens
//! the dump of the environment attributes to `builtin` (`core.tokens.tsv`); a planted fault (one
//! token dropped) is caught by both comparisons.

mod common;

use oxilean_syntax::grammar::{embedded, Compiler, InfoAlgebra, Record};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// The counts of the `records:` line of the manifest (`parser 1217, def 636, …; modules 2620;
/// tokens 503`), by word.
fn manifest_counts() -> BTreeMap<String, usize> {
    let line = embedded::MANIFEST
        .lines()
        .find_map(|l| l.strip_prefix("records: "))
        .expect("a records line in data/MANIFEST");
    let mut counts = BTreeMap::new();
    for part in line.split([',', ';']) {
        let mut words = part.split_whitespace();
        let (Some(word), Some(number)) = (words.next(), words.next()) else {
            continue;
        };
        if let Ok(n) = number.parse() {
            counts.insert(word.to_owned(), n);
        }
    }
    counts
}

fn record_counts(text: &str) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for record in Record::read_lines(text) {
        let record = record.expect("a record");
        *counts.entry(record.type_name()).or_insert(0) += 1;
    }
    counts
}

#[test]
fn the_embedded_core_loads_with_the_counts_of_the_manifest() {
    let manifest = manifest_counts();
    let want = |k: &str| *manifest.get(k).unwrap_or_else(|| panic!("{k} in MANIFEST"));
    let layer = embedded::core_layer().expect("the shipped data loads");
    assert_eq!(layer.parsers().len(), want("parser"));
    assert_eq!(layer.defs().count(), want("def"));
    assert_eq!(layer.categories().count(), want("category"));
    assert_eq!(layer.aliases().count(), want("alias"));
    assert!(
        layer.aliases().all(|a| a.value.is_some()),
        "every alias has its value"
    );
    assert!(layer.duplicate_keys().is_empty() && layer.duplicate_defs().is_empty());
    let main = record_counts(embedded::CORE_JSONL);
    assert_eq!(main.get("root").copied().unwrap_or(0), want("root"));
    assert_eq!(
        record_counts(embedded::CORE_CONSTS).get("const"),
        Some(&want("const"))
    );
    assert_eq!(
        record_counts(embedded::CORE_NAMESPACES).get("namespaces"),
        Some(&want("namespaces"))
    );
    assert_eq!(
        record_counts(embedded::CORE_MAPPINGS)
            .get("mapping")
            .copied()
            .unwrap_or(0),
        want("mapping")
    );
    assert_eq!(embedded::CORE_MODULES.lines().count(), want("modules"));
    assert_eq!(embedded::CORE_TOKENS.lines().count(), want("tokens"));
    assert_eq!(
        embedded::CORE_BUILTIN_TOKENS.lines().count(),
        want("builtin_tokens")
    );
    // Every parser record compiles from the embedded grammar.
    let grammar = Arc::new(embedded::core_grammar().expect("loads"));
    let compiler = Compiler::new(InfoAlgebra, grammar.clone());
    for entry in layer.parsers() {
        compiler
            .compile_tree(&entry.tree)
            .unwrap_or_else(|e| panic!("{} {}: {e}", entry.cat, entry.decl));
    }
}

/// The counts of the shipped toolchain grammar, pinned in code (W9 instrument, I6): the data
/// refresh of W9 moved `def` from 484 to 636 (152 definitions of parser-typed constants no
/// parser reaches, `stats.unreached_parser_consts` 215 of the header); a regeneration that
/// moves any of them must change this table on purpose, not only `data/MANIFEST`.
const PINNED_COUNTS: [(&str, usize); 8] = [
    ("parser", 1_217),
    ("def", 636),
    ("category", 30),
    ("root", 1),
    ("alias", 75),
    ("const", 1_775),
    ("tokens", 503),
    ("builtin_tokens", 242),
];

#[test]
fn the_shipped_counts_are_pinned() {
    let manifest = manifest_counts();
    for (word, pinned) in PINNED_COUNTS {
        assert_eq!(manifest.get(word).copied(), Some(pinned), "{word}");
    }
    let header = match Record::read_lines(embedded::CORE_JSONL).next() {
        Some(Ok(Record::Header(h))) => h,
        other => panic!("core.jsonl starts with {other:?}"),
    };
    let stats = header.stats.expect("the header has stats");
    assert_eq!(stats.unreached_parser_consts, Some(215));
    assert_eq!(stats.defs, Some(636));
    assert_eq!(stats.parsers, Some(1_217));
}

#[test]
fn the_embedded_texts_are_the_files_of_data() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    for (name, text) in embedded::FILES {
        let path = data.join(name);
        let on_disk =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(on_disk == text, "{name} differs from data/{name}");
        assert!(
            embedded::MANIFEST.contains(&format!("  {name}\n")),
            "{name} is listed in data/MANIFEST"
        );
    }
    let listed = embedded::MANIFEST
        .lines()
        .skip_while(|l| *l != "sha256:")
        .skip(1)
        .count();
    assert_eq!(
        listed,
        embedded::FILES.len(),
        "every listed file is embedded"
    );
}

/// Real Lean's empty-environment token table (`tests/fixtures/builtin_tokens.lean`).
const BUILTIN_TOKENS_OUT: &str = include_str!("fixtures/builtin_tokens.out");

/// The tokens of `table` not in the lines of each reference: real Lean's printed table and the
/// `builtin` attribution of `core.tokens.tsv`; and the reference tokens not in `table`.
fn builtin_table_differences(table: &BTreeSet<String>) -> BTreeSet<String> {
    let lean: BTreeSet<String> = BUILTIN_TOKENS_OUT.lines().map(str::to_owned).collect();
    let attributed: BTreeSet<String> = embedded::CORE_TOKENS_TSV
        .lines()
        .skip(1)
        .filter_map(|l| l.rsplit_once('\t'))
        .filter(|(_, module)| *module == "builtin")
        .map(|(token, _)| token.to_owned())
        .collect();
    let mut out: BTreeSet<String> = table.symmetric_difference(&lean).cloned().collect();
    out.extend(table.symmetric_difference(&attributed).cloned());
    out
}

/// The shipped table, as the lines of `data/core.builtin-tokens.txt` and as the table
/// [`embedded::builtin_tokens`] builds (every line is a token of it).
fn shipped() -> BTreeSet<String> {
    let lines: BTreeSet<String> = embedded::CORE_BUILTIN_TOKENS
        .lines()
        .map(str::to_owned)
        .collect();
    let table = embedded::builtin_tokens();
    for token in &lines {
        assert!(
            table.find(token).is_some(),
            "{token} is in builtin_tokens()"
        );
    }
    lines
}

/// The builtin token table: the same as real Lean's and as the dump's attribution, sorted as
/// Lean sorts (`String.<`, the order of UTF-8 bytes), no line twice.
#[test]
fn the_builtin_token_table_is_real_leans() {
    let table = shipped();
    assert_eq!(table.len(), 242);
    assert!(builtin_table_differences(&table).is_empty());
    assert_eq!(embedded::CORE_BUILTIN_TOKENS, BUILTIN_TOKENS_OUT);
    let lines: Vec<&str> = embedded::CORE_BUILTIN_TOKENS.lines().collect();
    assert!(lines.windows(2).all(|w| w[0].as_bytes() < w[1].as_bytes()));
}

/// FAULT: a table without the token `import` (the builtin table has it from the builtin
/// command parser `Lean.Parser.Command.import`, "not a real command, only for error messages",
/// `Lean/Parser/Command.lean`; `module` and `prelude` come only with `Module.updateTokens`) is
/// caught by both references, exactly by that token.
#[test]
fn builtin_token_table_fault_dropped_token_is_caught() {
    let mut table = shipped();
    assert!(table.remove("import"));
    assert_eq!(
        builtin_table_differences(&table),
        BTreeSet::from(["import".to_owned()])
    );
}

/// Real Lean prints the recorded table (skipped without `OXILEAN_LEAN_BIN`).
#[test]
fn builtin_tokens_fixture_is_what_real_lean_prints() {
    let Some(out) = common::run_lean_on_fixture("builtin_tokens.lean") else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    assert_eq!(out, BUILTIN_TOKENS_OUT);
}
