//! **The gate of task 4.5 on the corpus** (G-w): parser-typed definitions evaluated from their
//! source, parser attributes, `register_parser_alias`.
//!
//! The pass is `tests/command/pass.rs` with every handler of tasks 4.1-4.5
//! ([`Registry::all_with_parser`]) over **every file of gold**: every command whose kind has a
//! handler runs it from its tree in file order, as the mode-G driver prepares it, with the
//! tracker's declarations for name resolution, the section variables of the scope, and what the
//! evaluator knows about constants (the toolchain's signatures, the `def` records of other
//! modules, the constants the handlers produced for the earlier commands of the file; a constant
//! of the file no handler produced is foreign).
//!
//! Measured (by origin, the census `4.5/owned-4.5.tsv` of `OXILEAN_COMMAND_CENSUS`, written
//! before any handler of the task ran): the 44 commands declaring the parser-typed constants of
//! the dumps and the 2 `initialize register_parser_alias`. Compared with Lean's records:
//!
//! * the `def` record of each parser-typed definition (name, form, parameters, walked body,
//!   references, reason, type, module, lines = the command's range): every field equal, except
//!   the fields listed as not computable before the first run
//!   (`4.5/not-computable-before-measuring.tsv`: the type of `scriptParser`, printed by Lean's
//!   formatter), counted apart;
//! * the `parser` record of each parser attribute (`tree_form` `expr`: the tree is the walked
//!   value; declaration, kind, category, side, precedences, priority, scope, namespace,
//!   references; first tokens, filing and tokens through the crate's compiler);
//! * the `alias` record each `register_parser_alias` gives the importers (alias, constant, kind,
//!   value, arity, stack size, grouping), and **no alias in force in the declaring file**;
//! * the table changes of the next record (tokens, kinds, categories).
//!
//! The classification is measured over every declaration of the corpus: the parser-typed
//! constants the handler finds must be the census's 44 by origin and name (no false positive,
//! no false negative), and no declaration is left undecided.
//!
//! Variables: `OXILEAN_GOLD_ROOT`, `OXILEAN_GRAMMAR_ROOT`, `MATHLIB4_ROOT`,
//! `OXILEAN_SYNTAX_OUT` (output under `command/`), `OXILEAN_COMMAND_CENSUS`. A missing variable
//! fails the gate.

mod command;
mod gold;
#[path = "command/pass.rs"]
mod pass;

use command::{ALIAS_FIELDS, PDEF_FIELDS};
use gold::gates::setup;
use gold::table::{write_list, Gate, Table};
use oxilean_syntax::command::Registry;
use pass::{record, run_pass, CmdPlant, PassOut, PassSpec, PdefSpec};
use std::collections::{BTreeSet, HashSet};

const OUT: &str = "command";

/// The census before any handler of the task ran (`4.5/summary.json`): 46 owned commands
/// (attribute 11, def-expr 25, def-opaque 8, alias 2), 44 parser-typed constants.
const CENSUS_OWNED: u64 = 46;
const CENSUS_PARSER_TYPED: u64 = 44;
/// Parser records (one per parser attribute: `term_parser` 7, `command_parser` 4).
const CENSUS_PARSER_RECORDS: u64 = 11;
/// `def` records (def-expr 25 + def-opaque 8).
const CENSUS_DEF_RECORDS: u64 = 33;
/// `alias` records registered by the owned `initialize` commands.
const CENSUS_ALIASES: u64 = 2;
/// Fields listed as not computable before the first run.
const CENSUS_NOT_COMPUTABLE: u64 = 1;
/// The owned commands that end their file (`4.5/setaside-delta-last-of-file.tsv`).
const CENSUS_LAST_OF_FILE: u64 = 0;
/// The files holding an owned command.
const CENSUS_FILES: u64 = 11;

/// The owned commands by kind, pinned (the census's counts).
const NAMED: [(&str, u64); 2] = [
    ("owned Lean.Parser.Command.declaration", 44),
    ("owned Lean.Parser.Command.initialize", 2),
];

/// The pins of the gate's deterministic counts (from the census, written before the first
/// run); every count not listed is pinned at 0.
fn pinned(what: &str) -> u64 {
    match what {
        "parser compared" => CENSUS_PARSER_RECORDS,
        "delta compared" => CENSUS_OWNED - CENSUS_LAST_OF_FILE,
        "outcome registered" => CENSUS_PARSER_RECORDS,
        "outcome no-parser-effect" => CENSUS_OWNED - CENSUS_PARSER_RECORDS,
        "commands equal in every field" => CENSUS_OWNED,
        "files" => CENSUS_FILES,
        // Counted by the shared pass over every file of gold whatever the mode: the `… in`
        // commands around a declaration (the census decides the owned commands of task 4.5 by
        // origin; none of them is an `… in`). First run, 2026-12-02.
        "`… in` around an owned kind (task 4.3)" => 11_062,
        _ => 0,
    }
}

fn census_dir() -> std::path::PathBuf {
    let dir = std::env::var("OXILEAN_COMMAND_CENSUS").unwrap_or_else(|_| {
        panic!("OXILEAN_COMMAND_CENSUS must name the census directory (with 4.5/)")
    });
    std::path::Path::new(&dir).join("4.5")
}

/// The rows of a census table (comment and header lines skipped), as columns.
fn census_rows(file: &str) -> Vec<Vec<String>> {
    let path = census_dir().join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .skip(1)
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

fn col(row: &[String], i: usize) -> &str {
    row.get(i).map_or("", String::as_str)
}

/// `file<TAB>index` of the owned commands.
fn census_owned() -> HashSet<String> {
    census_rows("owned-4.5.tsv")
        .iter()
        .map(|r| format!("{}\t{}", col(r, 0), col(r, 1)))
        .collect()
}

/// `file<TAB>index<TAB>name` of the parser-typed constants (`parser-typed.tsv`: name, module,
/// key, i, …).
fn census_parser_typed() -> BTreeSet<String> {
    census_rows("parser-typed.tsv")
        .iter()
        .map(|r| format!("{}\t{}\t{}", col(r, 2), col(r, 3), col(r, 0)))
        .collect()
}

fn census_not_computable() -> HashSet<(String, String)> {
    census_rows("not-computable-before-measuring.tsv")
        .iter()
        .map(|r| (col(r, 0).to_owned(), col(r, 1).to_owned()))
        .collect()
}

/// The checks of task 4.5 the shared [`record`] does not make.
fn record_pdef(gate: &mut Gate, out: &PassOut, every_file: bool) {
    let t = &out.tally;
    let measured: BTreeSet<String> = out.owned_origins.iter().cloned().collect();
    let census: BTreeSet<String> = census_owned().into_iter().collect();
    gate.expect(
        "measured commands not in the census list",
        0,
        measured.difference(&census).count() as u64,
    );
    gate.expect(
        "census commands not measured",
        0,
        census.difference(&measured).count() as u64,
    );
    let found: BTreeSet<String> = out.pdef_found.iter().cloned().collect();
    let expected = census_parser_typed();
    gate.expect(
        "parser-typed constants found by the handler",
        CENSUS_PARSER_TYPED,
        found.len() as u64,
    );
    let false_pos: Vec<String> = found.difference(&expected).cloned().collect();
    let false_neg: Vec<String> = expected.difference(&found).cloned().collect();
    gate.expect(
        "parser-typed constants found that the census does not list",
        0,
        false_pos.len() as u64,
    );
    gate.expect(
        "census parser-typed constants the handler did not find",
        0,
        false_neg.len() as u64,
    );
    gate.expect(
        "declarations left undecided (not implemented or error)",
        0,
        out.pdef_undecided.len() as u64,
    );
    for f in &false_pos {
        gate.sample(format!("false positive\t{f}"));
    }
    for f in &false_neg {
        gate.sample(format!("false negative\t{f}"));
    }
    for u in out.pdef_undecided.iter().take(200) {
        gate.sample(format!("undecided\t{u}"));
    }
    gate.expect(
        "aliases in force in their declaring file",
        0,
        out.in_file_aliases,
    );
    gate.expect(
        "fields not computed (listed before the first run)",
        CENSUS_NOT_COMPUTABLE,
        out.not_computable.len() as u64,
    );
    for n in &out.not_computable {
        gate.note(format!("not computable: {n}"));
    }
    gate.expect(
        "tree_form differences",
        0,
        t.differ.get("tree_form").copied().unwrap_or(0),
    );
    for f in PDEF_FIELDS {
        gate.expect(
            &format!("{f} differences"),
            0,
            t.differ.get(f).copied().unwrap_or(0),
        );
        let n = t.compared.get(f).copied().unwrap_or(0);
        let skipped = out.not_computable.iter().filter(|x| x.ends_with(f)).count() as u64;
        gate.expect(
            &format!("def records compared ({f})"),
            CENSUS_DEF_RECORDS,
            n + skipped,
        );
    }
    for f in ALIAS_FIELDS {
        gate.expect(
            &format!("{f} differences"),
            0,
            t.differ.get(f).copied().unwrap_or(0),
        );
        gate.expect(
            &format!("alias records compared ({f})"),
            CENSUS_ALIASES,
            t.compared.get(f).copied().unwrap_or(0),
        );
    }
    // Pinned at the first run (logged in the task's progress log): the scalar constants and
    // mapping types the handler declared for later commands, the files read.
    let (scalars, mapping_types, files_read) = if every_file {
        EVERY_FILE_PINS
    } else {
        CENSUS_FILES_PINS
    };
    gate.pin("scalar constants declared", scalars, out.scalars);
    gate.pin("mapping types declared", mapping_types, out.mapping_types);
    gate.pin("files read", files_read, out.files_read);
}

/// First-run pins of the pass over the census's files (2026-12-02): scalar constants
/// declared, mapping types declared (`Superscript.Mapping`), files read.
const CENSUS_FILES_PINS: (u64, u64, u64) = (8, 1, CENSUS_FILES);
/// First-run pins of the pass over every file of gold (2026-12-02): scalar constants
/// declared, mapping types declared, files read (every gold file).
const EVERY_FILE_PINS: (u64, u64, u64) = (36, 1, 9332);

fn pass(name: &str, plant: CmdPlant, every_file: bool) -> Gate {
    let s = setup();
    let out_dir = gold::out_dir(OUT);
    let mut gate = Gate::start(&out_dir, name);
    let last = write_list(
        &out_dir,
        &format!("{name}-setaside-last-of-file"),
        &["origin: the last command of a file has no next record showing its delta".to_owned()],
    );
    gate.exceptions(
        &last,
        usize::try_from(CENSUS_LAST_OF_FILE).unwrap_or(0),
        "set aside by origin before the pass: a last command's delta is not observable",
    );
    let mut rows = Table::create(
        &out_dir,
        &format!("{name}-files"),
        &["file", "owned", "equal"],
    );
    let mut diffs = Table::create(
        &out_dir,
        &format!("{name}-differences"),
        &["file", "i", "line", "field", "lean", "ours"],
    );
    let registry = Registry::all_with_parser();
    let pdef = PdefSpec {
        measured: census_owned(),
        not_computable: census_not_computable(),
        every_file,
    };
    let spec = PassSpec {
        registry: &registry,
        owner: "4.5",
        file_filter: None,
        pdef: Some(&pdef),
        observer: None,
    };
    let out = run_pass(&s, &spec, plant, &mut rows, &mut diffs);
    write_list(&out_dir, &format!("{name}-owned"), &out.owned_origins);
    write_list(&out_dir, &format!("{name}-found"), &out.pdef_found);
    write_list(&out_dir, &format!("{name}-undecided"), &out.pdef_undecided);
    record(
        &mut gate,
        &out,
        CENSUS_OWNED,
        CENSUS_LAST_OF_FILE,
        pinned,
        &NAMED,
    );
    record_pdef(&mut gate, &out, every_file);
    gate
}

/// **The gate**: every declaration of gold classified, every owned command measured.
#[test]
#[ignore = "corpus gate: needs OXILEAN_GOLD_ROOT, OXILEAN_GRAMMAR_ROOT, MATHLIB4_ROOT, OXILEAN_COMMAND_CENSUS"]
fn command_parser_gate() {
    pass("command-parser", CmdPlant::default(), true).finish();
}

/// The gate over the files of the census only (quick: the classification of their
/// declarations, every owned command measured).
#[test]
#[ignore = "corpus gate: needs the gate's variables"]
fn command_parser_gate_census_files() {
    pass("command-parser-census-files", CmdPlant::default(), false).finish();
}

#[cfg(feature = "instrument-faults")]
mod faults {
    use super::*;
    use oxilean_syntax::command::CommandFault;

    fn with(fault: CommandFault) -> CmdPlant {
        CmdPlant {
            fault: Some(fault),
            ..CmdPlant::default()
        }
    }

    /// FAULT: `leading_parser` without its `withAntiquot` (the files of the census only).
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_parser_fault_drop_antiquot() {
        pass(
            "command-parser-fault-drop-antiquot",
            with(CommandFault::PdefDropAntiquot),
            false,
        )
        .assert_caught(&[
            "first_tokens differences",
            "pdef.body differences",
            "pdef.refs differences",
            "refs differences",
            "tokens differences",
            "tree differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: the alias takes effect in the declaring file (the files of the census only).
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_parser_fault_alias_in_declaring_file() {
        pass(
            "command-parser-fault-alias-here",
            with(CommandFault::AliasInDeclaringFile),
            false,
        )
        .assert_caught(&["aliases in force in their declaring file"]);
    }
}
