//! The measuring instrument of mode G (task 2.1): reading the gold dump, the grammar dump and
//! the corpus sources from disk, and the result tables of the gates.
//!
//! Everything that touches files lives here (tests only); the library parts it drives are
//! [`oxilean_syntax::env`] (the ordered state) and [`oxilean_syntax::module`] (module order,
//! line endings).
//!
//! * [`reader`]: the streaming reader of the gold dump (`OXILEAN_GOLD_ROOT`), sets per command.
//! * [`dump`]: the grammar dump (`OXILEAN_GRAMMAR_ROOT`, format 2 or the study's format 1):
//!   layers, per-file dumps, gold's `category:kind` entries resolved by (category, declaration).
//! * [`builder`]: the parsers of the driver's entries, information compiled from their records.
//! * [`source`]: the driver's environment (ordered state, constants, in-file registrations).
//! * [`report`]: the names and pins of the expectations of the task-2.2 gates.
//! * [`reference`]: the independent references of the information the driver files (each
//!   record's tokens, first tokens and filing against the dump's raw record; the entries an
//!   `open … in` activates against the dump's scoped records; W9 instrument, I1 and I3).
//! * [`table`]: result tables (one row per file, one summary per gate) in `OXILEAN_SYNTAX_OUT`.
//! * [`scoped`]: the scoped tokens an `open` inside a command activates (gold's state does not
//!   reflect `… in` opens); gold's `open` strings for the library's `resolve_namespace`.
//! * [`choice`]: the choice-order prediction shared by the choice gates.
//! * [`context`]: the mode-G driver of task 2.2 (the context tracker's preparation of every
//!   command, the environment snapshot, the stand-in parser, the Verso reading).
//! * [`gates`]: the gates of task 2.2 (cause lists, the measuring pass, planted faults);
//!   [`dynquot`]: the dynamic-quotation gate.
//! * [`headers`]: the header states of a pass, cached by what determines them (I5).
//! * [`sources`]: the corpus sources (`MATHLIB4_ROOT`) as Lean parses them (`crlfToLf`).
//! * [`timing`]: the snapshot timing pass with the comparison of the incremental state against
//!   the state rebuilt from its entries.
//!
//! # Adding a gate
//!
//! A gate is an `#[ignore]` test in a `tests/gold_*.rs` binary that fails when a variable it
//! needs is missing ([`dir_var`], [`gold_root`], [`dump::DumpRoot::from_env`]), walks
//! [`reader::corpus_files`] with [`reader::GoldFile::open`], writes one row per file into a
//! [`table::Table`] as it goes (so a cut-off loses little), and ends with
//! [`table::Gate::finish`], which writes `<name>.summary.json` (expected, measured, exceptions)
//! and fails the test when measured and expected differ. Exception lists are written to the
//! output directory **before** the pass, by a rule, with [`table::write_list`].

#![allow(dead_code)]

pub mod builder;
pub mod choice;
pub mod context;
pub mod dump;
pub mod dynquot;
pub mod engine;
pub mod gates;
pub mod headers;
pub mod positions;
pub mod reader;
pub mod reference;
pub mod report;
pub mod scoped;
pub mod side;
pub mod source;
pub mod sources;
pub mod table;
pub mod timing;

use oxilean_syntax::module::Import;
use oxilean_syntax::name::Name;
use std::collections::HashMap;
use std::path::PathBuf;

/// `OXILEAN_GOLD_ROOT`: the gold dump (the directory with `_FORMAT.txt`).
pub const ENV_GOLD_ROOT: &str = "OXILEAN_GOLD_ROOT";
/// `OXILEAN_GRAMMAR_ROOT`: the grammar dump.
pub const ENV_GRAMMAR_ROOT: &str = "OXILEAN_GRAMMAR_ROOT";
/// `MATHLIB4_ROOT`: the Mathlib checkout the gold dump was made from (sources of the corpus).
pub const ENV_MATHLIB4_ROOT: &str = "MATHLIB4_ROOT";
/// `OXILEAN_SYNTAX_OUT`: where tables are written.
pub const ENV_SYNTAX_OUT: &str = "OXILEAN_SYNTAX_OUT";
/// `OXILEAN_MODORDER_ROOT`: Lean's module graph and the module orders Lean printed for sample
/// files (`allroots.graph.txt`, `files/*.txt`).
pub const ENV_MODORDER_ROOT: &str = "OXILEAN_MODORDER_ROOT";

/// The directory named by `var`. The gates are `#[ignore]` tests run on purpose: a missing or
/// wrong variable fails them (it never turns a gate into a silent pass).
pub fn dir_var(var: &str) -> PathBuf {
    match std::env::var_os(var).map(PathBuf::from) {
        Some(dir) if dir.is_dir() => dir,
        Some(dir) => panic!("{var} = {} is not a directory", dir.display()),
        None => panic!("{var} is not set (the gate needs it)"),
    }
}

/// The gold root `OXILEAN_GOLD_ROOT` (a directory with `_FORMAT.txt`); panics otherwise.
pub fn gold_root() -> PathBuf {
    let root = dir_var(ENV_GOLD_ROOT);
    assert!(
        root.join("_FORMAT.txt").exists(),
        "{} has no _FORMAT.txt (not a gold dump)",
        root.display()
    );
    root
}

/// The output directory: `OXILEAN_SYNTAX_OUT/<sub>`, or a directory below the system's
/// temporary directory.
pub fn out_dir(sub: &str) -> PathBuf {
    let base = std::env::var_os(ENV_SYNTAX_OUT)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("oxilean-syntax-gold"));
    let dir = base.join(sub);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir
}

fn flag(s: &str) -> bool {
    s == "1"
}

/// Reads `allroots.graph.txt` of `OXILEAN_MODORDER_ROOT`: per module, the imports its `.olean`
/// records (`G <module> is_module=<b> <import>:<all>:<exported>:<meta> …`).
pub fn read_module_graph(text: &str) -> HashMap<Name, Vec<Import>> {
    let mut graph = HashMap::new();
    for line in text.lines().filter(|l| l.starts_with("G ")) {
        let mut words = line[2..].split(' ').filter(|w| !w.is_empty());
        let module = Name::from_display(words.next().expect("a module")).expect("a module name");
        let imports = words
            .filter(|w| !w.starts_with("is_module="))
            .map(|w| {
                let mut parts = w.rsplitn(4, ':');
                let is_meta = flag(parts.next().expect("meta"));
                let is_exported = flag(parts.next().expect("exported"));
                let import_all = flag(parts.next().expect("all"));
                let name = parts.next().expect("module");
                Import {
                    module: Name::from_display(name).expect("a module name"),
                    import_all,
                    is_exported,
                    is_meta,
                }
            })
            .collect();
        graph.insert(module, imports);
    }
    graph
}
