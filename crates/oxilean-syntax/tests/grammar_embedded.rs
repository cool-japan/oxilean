//! The toolchain grammar compiled into the library (`grammar::embedded`): it loads through the
//! grammar loader, its record counts are those `data/MANIFEST` states, and the embedded texts are
//! the files of `data/` byte for byte.

use oxilean_syntax::grammar::{embedded, Compiler, InfoAlgebra, Record};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// The counts of the `records:` line of the manifest (`parser 1217, def 484, …; modules 2620;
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
    // Every parser record compiles from the embedded grammar.
    let grammar = Arc::new(embedded::core_grammar().expect("loads"));
    let compiler = Compiler::new(InfoAlgebra, grammar.clone());
    for entry in layer.parsers() {
        compiler
            .compile_tree(&entry.tree)
            .unwrap_or_else(|e| panic!("{} {}: {e}", entry.cat, entry.decl));
    }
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
