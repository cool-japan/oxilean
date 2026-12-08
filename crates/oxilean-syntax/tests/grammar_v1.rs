//! The pinned v1 grammar dump read through the record types of `oxilean_syntax::grammar`.
//!
//! Runs only when `OXILEAN_GRAMMAR_ROOT` names the directory of a format-1 grammar dump (the one
//! with `core.jsonl`, whose header has no `format`); otherwise the tests print `skipped: …` and
//! pass (the usual root is a format-2 dump, read by `dump_v2` and the `grammar_*` gates). Every record of every `.jsonl` file
//! is read into a `Record` and written back; the result must be the JSON that was read, where a
//! `null` field counts as absent. The side files are read through `TsvTable` or as line lists
//! and compared with the counts of the headers.

use oxilean_syntax::grammar::{Record, TsvTable, TOKENS_COLUMNS};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ENV_GRAMMAR_ROOT: &str = "OXILEAN_GRAMMAR_ROOT";

fn grammar_root() -> Option<PathBuf> {
    let root = match std::env::var_os(ENV_GRAMMAR_ROOT) {
        Some(root) if !root.is_empty() => PathBuf::from(root),
        _ => {
            eprintln!("skipped: {ENV_GRAMMAR_ROOT} is not set");
            return None;
        }
    };
    let core = read(&root.join("core.jsonl"));
    let first = core.lines().next().unwrap_or_default();
    match Record::from_json_line(first) {
        Ok(Record::Header(header)) if header.format_version() == 1 => Some(root),
        Ok(Record::Header(header)) => {
            eprintln!(
                "skipped: {ENV_GRAMMAR_ROOT} names a format-{} dump; this test reads format 1",
                header.format_version()
            );
            None
        }
        other => panic!("{}: the first line is no header: {other:?}", root.display()),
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

/// Reads a `.jsonl` file through `Record`, checks the round trip of every line and returns the
/// number of records per type.
fn round_trip_file(path: &Path) -> BTreeMap<&'static str, usize> {
    let text = read(path);
    let mut counts = BTreeMap::new();
    for (index, (line, record)) in text.lines().zip(Record::read_lines(&text)).enumerate() {
        let record = record.unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let original: Value = serde_json::from_str(line).expect("the line is JSON");
        let written = serde_json::to_value(&record).expect("a record can be written");
        assert!(
            without_nulls(written.clone()) == without_nulls(original.clone()),
            "{}:{}: the record does not round-trip\n read: {original}\nwrote: {written}",
            path.display(),
            index + 1
        );
        *counts.entry(record.type_name()).or_insert(0) += 1;
    }
    assert_eq!(
        counts.values().sum::<usize>(),
        text.lines().count(),
        "{}: a line was skipped",
        path.display()
    );
    counts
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
fn environment_dumps_round_trip() {
    let Some(root) = grammar_root() else { return };
    for env in ["core", "mathlib"] {
        let main = round_trip_file(&root.join(format!("{env}.jsonl")));
        assert_eq!(main.get("header"), Some(&1), "{env}: one header");
        assert!(
            main.get("parser").is_some_and(|count| *count > 1000),
            "{env}: {main:?}"
        );
        assert!(
            main.get("def").is_some_and(|count| *count > 400),
            "{env}: {main:?}"
        );
        assert!(
            main.get("category").is_some_and(|count| *count >= 30),
            "{env}: {main:?}"
        );
        let aliases = round_trip_file(&root.join(format!("{env}.aliases.jsonl")));
        assert_eq!(
            aliases.len(),
            1,
            "{env}: only alias records in the alias file: {aliases:?}"
        );

        // The header's counts against the files.
        let text = read(&root.join(format!("{env}.jsonl")));
        let Some(Ok(Record::Header(header))) = Record::read_lines(&text).next() else {
            panic!("{env}: the first record is the header")
        };
        assert_eq!(
            header.format_version(),
            1,
            "{env}: the pinned dump is format 1"
        );
        assert_eq!(header.env.as_deref(), Some(env));
        let lines = |name: &str| read(&root.join(format!("{env}.{name}"))).lines().count();
        assert_eq!(
            Some(lines("modules.txt")),
            header.modules.map(|n| n as usize)
        );
        assert_eq!(
            Some(lines("tokens.txt")),
            header.token_count.map(|n| n as usize)
        );
        assert_eq!(
            Some(lines("defs.txt")),
            header
                .stats
                .as_ref()
                .and_then(|s| s.defs)
                .map(|n| n as usize)
        );
        assert_eq!(
            main.get("def").copied(),
            header
                .stats
                .as_ref()
                .and_then(|s| s.defs)
                .map(|n| n as usize)
        );
        assert_eq!(
            main.get("parser").copied(),
            header
                .stats
                .as_ref()
                .and_then(|s| s.parsers)
                .map(|n| n as usize)
        );
        assert_eq!(
            main.get("category").copied(),
            header.categories.map(|n| n as usize)
        );
        assert_eq!(
            aliases.get("alias").copied(),
            header.aliases.map(|n| n as usize)
        );
        let tokens = TsvTable::parse(&read(&root.join(format!("{env}.tokens.tsv"))))
            .expect("the token table");
        assert_eq!(tokens.columns, TOKENS_COLUMNS);
        assert_eq!(
            Some(tokens.rows.len()),
            header.token_count.map(|n| n as usize)
        );
    }
}

#[test]
fn per_file_dumps_round_trip() {
    let Some(root) = grammar_root() else { return };
    let mut files = Vec::new();
    jsonl_files_below(&root.join("local"), &mut files);
    assert!(
        files.len() > 100,
        "per-file dumps under local/: {}",
        files.len()
    );
    let mut total: BTreeMap<&'static str, usize> = BTreeMap::new();
    for file in &files {
        let counts = round_trip_file(file);
        assert_eq!(
            counts.get("header"),
            Some(&1),
            "{}: one header",
            file.display()
        );
        for (kind, count) in counts {
            *total.entry(kind).or_insert(0) += count;
        }
    }
    assert_eq!(total.get("header"), Some(&files.len()));
    assert!(
        total.get("parser").is_some_and(|count| *count > 500),
        "{total:?}"
    );
    eprintln!("per-file dumps: {} files, {total:?}", files.len());
}
