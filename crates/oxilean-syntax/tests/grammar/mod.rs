//! Support of the grammar gates (task 1.4): the dump root, reading it, and the measuring
//! harness. Shared by the `grammar_*` test binaries; each uses a part of it.
#![allow(dead_code)]

pub mod harness;

use oxilean_syntax::grammar::{GrammarLayer, LayerKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The directory of the grammar dump (`OXILEAN_GRAMMAR_ROOT`).
pub const ENV_GRAMMAR_ROOT: &str = "OXILEAN_GRAMMAR_ROOT";
/// Where measurements are written (`OXILEAN_SYNTAX_OUT`).
pub const ENV_SYNTAX_OUT: &str = "OXILEAN_SYNTAX_OUT";

/// The text of a file under the dump directory.
pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The format of the dump in `root`: the `format` of the header of `core.jsonl` (1 when absent).
pub fn dump_format(root: &Path) -> u32 {
    use std::io::BufRead;
    let path = root.join("core.jsonl");
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut first = String::new();
    std::io::BufReader::new(file)
        .read_line(&mut first)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match oxilean_syntax::grammar::Record::from_json_line(first.trim_end()) {
        Ok(oxilean_syntax::grammar::Record::Header(header)) => header.format_version(),
        other => panic!("{}: the first line is no header: {other:?}", path.display()),
    }
}

/// The dump root `OXILEAN_GRAMMAR_ROOT`, when it names a format-2 dump whose `core.READY` marker
/// exists; otherwise `None` after printing `skipped: …`.
pub fn root() -> Option<PathBuf> {
    let Some(root) = std::env::var_os(ENV_GRAMMAR_ROOT).map(PathBuf::from) else {
        eprintln!("skipped: {ENV_GRAMMAR_ROOT} is not set");
        return None;
    };
    if !root.join("core.READY").exists() {
        eprintln!(
            "skipped: {} has no core.READY (the dump is not complete)",
            root.display()
        );
        return None;
    }
    match dump_format(&root) {
        2 => Some(root),
        format => {
            eprintln!("skipped: {ENV_GRAMMAR_ROOT} names a format-{format} dump; this test reads format 2");
            None
        }
    }
}

/// The root of a complete Mathlib dump (`mathlib.READY`), for the `#[ignore]` gates: a missing
/// variable or an incomplete dump fails them.
pub fn mathlib_root() -> PathBuf {
    let root = root().unwrap_or_else(|| {
        panic!("{ENV_GRAMMAR_ROOT} must name a complete format-2 grammar dump (the gate needs it)")
    });
    assert!(
        root.join("mathlib.READY").exists(),
        "{} has no mathlib.READY",
        root.display()
    );
    root
}

/// The text of an environment dump: `<env>.jsonl` and the side files the loader reads
/// (`<env>.aliases.jsonl`, `<env>.mappings.jsonl`, `<env>.consts.jsonl`).
pub fn env_texts(root: &Path, env: &str) -> (String, String) {
    let main = read(&root.join(format!("{env}.jsonl")));
    let mut side = String::new();
    for suffix in ["aliases", "mappings", "consts"] {
        side.push_str(&read(&root.join(format!("{env}.{suffix}.jsonl"))));
    }
    (main, side)
}

/// A loaded environment layer: `<env>.jsonl` with its computed fields stripped, and its side
/// files.
pub fn env_layer(root: &Path, env: &str, kind: LayerKind) -> Arc<GrammarLayer> {
    let (main, side) = env_texts(root, env);
    let mut layer =
        GrammarLayer::parse(kind, &harness::strip(&main)).expect("the environment dump loads");
    layer.add_text(&side).expect("the side files load");
    Arc::new(layer)
}

/// Every `.jsonl` file below `dir`, sorted.
pub fn jsonl_files_below(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.expect("a directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            jsonl_files_below(&path, out);
        } else if path.extension().is_some_and(|x| x == "jsonl") {
            out.push(path);
        }
    }
}

/// Writes a measurement file into `OXILEAN_SYNTAX_OUT` (when set) and returns its path.
pub fn write_out(name: &str, text: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os(ENV_SYNTAX_OUT)?);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Some(path)
}
