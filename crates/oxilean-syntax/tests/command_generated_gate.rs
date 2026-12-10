//! **The gate of task 4.4 on the corpus**: the commands that generate syntax-defining commands:
//! `register_simp_attr`, `register_grind_attr`, `register_label_attr` (core macros),
//! `name_poly_vars`, `name_power_vars` and `unsuppress_compilation … in` (Mathlib).
//!
//! The pass is `tests/command/pass.rs` with every handler of tasks 4.1-4.4
//! ([`Registry::all_with_generated`]): every command whose kind has a handler runs it from its
//! tree in file order; the commands of task 4.4 are measured against Lean's `parser` records
//! (matched by declaration and category) and the table changes of the next record. For
//! `unsuppress_compilation … in` (a wrapper of owner 4.4) the carried command (a `notation3` or
//! a `macro`) is measured, in the scope of the command itself.
//!
//! Set aside by origin, counted before the pass (census `4.4/` in `OXILEAN_COMMAND_CENSUS`): the
//! last command of a file (1: `Mathlib/Tactic/Attr/Register.lean`, command 22: its delta is not
//! observable). The pass writes the measured commands and the last ones by origin
//! (`<name>-owned.list`, `<name>-last-of-file.list`); the gate compares the measured list with
//! the census list `4.4/owned-4.4.tsv` of `OXILEAN_COMMAND_CENSUS` by origin.
//!
//! Variables: `OXILEAN_GOLD_ROOT`, `OXILEAN_GRAMMAR_ROOT`, `MATHLIB4_ROOT`,
//! `OXILEAN_SYNTAX_OUT` (output under `command/`), `OXILEAN_COMMAND_CENSUS` (the census directory).
//! A missing variable fails the gate.

mod command;
mod gold;
#[path = "command/pass.rs"]
mod pass;

use gold::context::{read_tree_text, FileRecords};
use gold::gates::{setup, Setup};
use gold::reader::{corpus_files, GoldFile};
use gold::table::{write_list, Gate, Table};
use oxilean_syntax::command::Registry;
use pass::{record, run_pass, CmdPlant, PassSpec};
use std::collections::BTreeSet;

const OUT: &str = "command";

/// The commands of task 4.4 counted by the census before any handler ran
/// (`4.4/owned-4.4.tsv`): `register_simp_attr` 21, `name_poly_vars` 4, `name_power_vars` 4,
/// `unsuppress_compilation … in` 3, `register_grind_attr` 3, `register_label_attr` 1.
const CENSUS_OWNED: u64 = 36;
/// Of them, the last command of its file (`4.4/setaside-delta-last-of-file.tsv`).
const CENSUS_LAST_OF_FILE: u64 = 1;
/// The grammar-dump parser records of the owned commands (census `rec_parser`): simp 21 x 2,
/// grind 3 x 4, label 1, `name_poly_vars` 3+3+3+3, `name_power_vars` 2+3+2+2, unsuppress 3 x 1.
const CENSUS_PARSER_RECORDS: u64 = 79;

/// The owned commands by kind, pinned (the census's own counts).
const NAMED: [(&str, u64); 6] = [
    (
        "owned Lean.Meta.Grind._root_.Lean.Parser.Command.registerGrindAttr",
        3,
    ),
    (
        "owned Lean.Meta.Simp._root_.Lean.Parser.Command.registerSimpAttr",
        21,
    ),
    ("owned Lean._root_.Lean.Parser.Command.registerLabelAttr", 1),
    ("owned Mathlib.Tactic.namePolyVarsOver", 4),
    ("owned Mathlib.Tactic.namePowerVarsOver", 4),
    ("owned commandUnsuppress_compilationIn_", 3),
];

/// The pins of the gate's deterministic counts, written from the census before the first run
/// (see the task's progress log); every count not listed is pinned at 0.
fn pinned(what: &str) -> u64 {
    match what {
        // Every registration has its record and its tokens compared.
        "parser compared" => CENSUS_PARSER_RECORDS,
        "outcome registered" | "commands equal in every field" => CENSUS_OWNED,
        // 36 commands less the last one of its file.
        "delta compared" => CENSUS_OWNED - CENSUS_LAST_OF_FILE,
        // Register.lean, Basify/Attr.lean, GrindAttrs.lean, the three files with
        // `name_power_vars`, the four with `name_poly_vars` and the two with
        // `unsuppress_compilation`.
        "files" => 12,
        _ => 0,
    }
}

/// The census list by origin (`file<TAB>index`): `4.4/owned-4.4.tsv` in the directory
/// `OXILEAN_COMMAND_CENSUS`.
fn census_origins() -> BTreeSet<String> {
    let dir = std::env::var("OXILEAN_COMMAND_CENSUS").unwrap_or_else(|_| {
        panic!("OXILEAN_COMMAND_CENSUS must name the census directory (with 4.4/owned-4.4.tsv)")
    });
    let path = std::path::Path::new(&dir).join("4.4").join("owned-4.4.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut f = l.split('\t');
            format!("{}\t{}", f.next().unwrap_or(""), f.next().unwrap_or(""))
        })
        .collect()
}

/// The commands among the measured ones that name variables (`name_poly_vars`,
/// `name_power_vars`) whose variable list holds two variables with the same generated name
/// (`mkNameFromParserSyntax`: the capitalised text, so `x` and `X` clash), counted from the
/// gold trees independently of the handlers. The corpus has none, so the layer of earlier
/// sub-commands ([`oxilean_syntax::command::layer`]) cannot change a registration of it: the
/// planted fault `SubCommandsWithoutLayer` is caught by `tests/command_generated_lean.rs`
/// instead.
fn clashing_variable_lists(s: &Setup, owned: &[String]) -> u64 {
    let mut clashes = 0;
    let mut by_file: std::collections::BTreeMap<&str, Vec<usize>> = Default::default();
    for o in owned {
        if let Some((file, i)) = o.split_once('\t') {
            if let Ok(i) = i.parse::<usize>() {
                by_file.entry(file).or_default().push(i);
            }
        }
    }
    for path in corpus_files(&s.gold_root) {
        let records = FileRecords::load(GoldFile::open(&s.gold_root, &path));
        let Some(indices) = by_file.get(records.key.as_str()) else {
            continue;
        };
        for &k in indices {
            let oracle = records.oracle(k);
            if !(oracle.kind.ends_with("namePolyVarsOver")
                || oracle.kind.ends_with("namePowerVarsOver"))
            {
                continue;
            }
            let tree = read_tree_text(&records.key, k, &oracle.tree);
            let mut seen = BTreeSet::new();
            for v in tree.get_arg(1).get_args().iter().step_by(2) {
                let text = v.get_id().to_string();
                if !seen.insert(oxilean_syntax::command::lit::capitalize(&text)) {
                    clashes += 1;
                }
            }
        }
    }
    clashes
}

fn pass(name: &str, plant: CmdPlant) -> Gate {
    let census = census_origins();
    let s = setup();
    let out_dir = gold::out_dir(OUT);
    let mut gate = Gate::start(&out_dir, name);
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
    let registry = Registry::all_with_generated();
    let spec = PassSpec {
        registry: &registry,
        owner: "4.4",
        file_filter: None,
        pdef: None,
        observer: None,
    };
    let out = run_pass(&s, &spec, plant, &mut rows, &mut diffs);
    write_list(&out_dir, &format!("{name}-owned"), &out.owned_origins);
    let last = write_list(&out_dir, &format!("{name}-last-of-file"), &out.last_origins);
    gate.exceptions(
        &last,
        usize::try_from(CENSUS_LAST_OF_FILE).unwrap_or(0),
        "set aside by origin before the pass: a last command's delta is not observable",
    );
    gate.expect(
        "last commands of a file by origin",
        CENSUS_LAST_OF_FILE,
        out.last_origins.len() as u64,
    );
    let measured: BTreeSet<String> = out.owned_origins.iter().cloned().collect();
    gate.expect(
        "measured commands not in the census list (by origin)",
        0,
        measured.difference(&census).count() as u64,
    );
    gate.expect(
        "census commands not measured (by origin)",
        0,
        census.difference(&measured).count() as u64,
    );
    gate.expect(
        "variable lists with two variables of the same generated name",
        0,
        clashing_variable_lists(&s, &out.owned_origins),
    );
    record(
        &mut gate,
        &out,
        CENSUS_OWNED,
        CENSUS_LAST_OF_FILE,
        pinned,
        &NAMED,
    );
    gate
}

/// **The gate**: every command of task 4.4 in gold, measured.
#[test]
#[ignore = "corpus gate: needs OXILEAN_GOLD_ROOT, OXILEAN_GRAMMAR_ROOT, MATHLIB4_ROOT, OXILEAN_COMMAND_CENSUS"]
fn command_generated_gate() {
    pass("command-generated", CmdPlant::default()).finish();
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

    /// FAULT: the simproc attribute keeps the name of the simp attribute
    /// (`simpAttrNameToSimprocAttrName` not applied): the second `syntax` of each
    /// `register_simp_attr` is "already declared", so 21 registrations are missing.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_generated_fault_simproc_name_underived() {
        pass(
            "command-generated-fault-simproc-name",
            with(CommandFault::SimprocNameUnderived),
        )
        .assert_caught(&[
            "record-shape problems",
            "delta.akind_add differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: the identifiers of the macro's quotation lose the parser constants resolved where
    /// the macro is defined: `Parser.Tactic.simpPre` is not a name in Mathlib's root namespace.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_generated_fault_drop_macro_preresolution() {
        pass(
            "command-generated-fault-macro-preresolution",
            with(CommandFault::DropMacroPreresolution),
        )
        .assert_caught(&[
            "elaboration errors where Lean reported none or wrote records",
            // The last command of Register.lean becomes an error too: its delta is not
            // "not observable" any more (amended after the first run, progress log).
            "owned commands without a measured delta (last of file)",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: `unsuppress_compilation … in` elaborates its command inside a section: the `local`
    /// registrations of the carried command are gone when the section ends.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_generated_fault_unsuppress_in_section() {
        pass(
            "command-generated-fault-unsuppress-section",
            with(CommandFault::UnsuppressInSection),
        )
        .assert_caught(&[
            "record-shape problems",
            "delta.tok_add differences",
            "delta.akind_add differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: the kind is built without the current namespace (the commands that run inside a
    /// namespace: `name_poly_vars` in `WeierstrassCurve`, `name_power_vars` in `PowerSeries`).
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_generated_fault_kind_namespace() {
        pass(
            "command-generated-fault-kind-ns",
            with(CommandFault::KindWithoutNamespace),
        )
        .assert_caught(&[
            "kind differences",
            "tree differences",
            gold::table::PINS_MOVED,
        ]);
    }
}
