//! **The gate of task 4.3 on the corpus**: `notation3`, `scoped[NS] …` and `… in …` around a
//! syntax-defining command.
//!
//! The pass is `tests/command/pass.rs` with every handler of tasks 4.1-4.3
//! ([`Registry::all_with_wrapped`]): every command whose kind has a handler runs it from its tree
//! in file order; the commands of task 4.3 are measured against Lean's `parser` records and the
//! table changes of the next record. A wrapper (`… in`, `scoped[NS]`) is a command of task 4.3
//! when the command it carries has a handler of its own (the census's rule: `scoped[NS]
//! attribute …` is not syntax-defining). The command after `… in` is elaborated in the scope the
//! context tracker computes for `section C₁` ([`oxilean_syntax::command::scope::tracker_scope`]);
//! the deltas are measured in the enclosing scope (what survives the `end` of the expansion).
//!
//! Set aside by origin, counted before the pass (census `4.3/` in `OXILEAN_COMMAND_CENSUS`): the last command of a
//! file (9: its delta is not observable). The pass writes the measured commands and the last ones
//! by origin (`<name>-owned.list`, `<name>-last-of-file.list`); the gate compares the measured
//! list with the census list `4.3/owned-4.3.tsv` of `OXILEAN_COMMAND_CENSUS` by origin.
//!
//! Variables: `OXILEAN_GOLD_ROOT`, `OXILEAN_GRAMMAR_ROOT`, `MATHLIB4_ROOT`,
//! `OXILEAN_SYNTAX_OUT` (output under `command/`), `OXILEAN_COMMAND_CENSUS` (the census directory). A
//! missing variable fails the gate.

mod command;
mod gold;
#[path = "command/pass.rs"]
mod pass;

use gold::gates::setup;
use gold::table::{write_list, Gate, Table};
use oxilean_syntax::command::Registry;
use pass::{record, run_pass, CmdPlant, PassSpec};
use std::collections::BTreeSet;

const OUT: &str = "command";

/// The commands of task 4.3 counted by the census before any handler ran
/// (`4.3/owned-4.3.tsv` of the census directory, from the census of task 4.1): `notation3` 181,
/// `scoped[NS]` around `notation` 193, a mixfix command 71, `notation3` 49, and 58 `… in`
/// around a syntax-defining command (elab 22, notation 6, elab_rules 8, macro 4, syntax 3,
/// notation3 3, macro_rules 3, mixfix 2, `scoped[NS]` 7).
const CENSUS_OWNED: u64 = 552;
/// Of them, the last command of its file (`census/setaside-delta-last-of-file.tsv`).
const CENSUS_LAST_OF_FILE: u64 = 9;

/// The pins of the gate's deterministic counts, measured by its first full pass (2026-12-02,
/// logged in the task's progress log); every count not listed is pinned at 0.
/// The owned commands by kind, pinned (W9 instrument 2, K1; the notes of the merged W9a run,
/// `w9-merge-work/out/command/command-wrapped.summary.json`).
const NAMED: [(&str, u64); 3] = [
    ("owned Lean.Parser.Command.in", 58),
    ("owned Mathlib.Notation3.notation3", 181),
    ("owned Mathlib.Tactic.scopedNS", 313),
];

fn pinned(what: &str) -> u64 {
    match what {
        // notation3 181 + 49 + 3 + 2, scoped[NS] notation 193 + 4, mixfix 71 + 1, and `… in`
        // around notation 6, elab 22, macro 4, syntax 3, mixfix 2.
        "parser compared" | "outcome registered" => 541,
        // 552 measured commands less the 9 last of their file.
        "delta compared" => 543,
        "commands equal in every field" => 552,
        "files" => 289,
        // `… in` around `notation3` (3) and around `scoped[NS] notation3` (2).
        "`… in` around an owned kind (task 4.3)" => 5,
        // `… in` around `elab_rules` (8) and `macro_rules` (3).
        "outcome no-parser-effect" => 11,
        _ => 0,
    }
}

/// The census list by origin (`file<TAB>index`): `4.3/owned-4.3.tsv` in the directory
/// `OXILEAN_COMMAND_CENSUS`.
fn census_origins() -> BTreeSet<String> {
    let dir = std::env::var("OXILEAN_COMMAND_CENSUS").unwrap_or_else(|_| {
        panic!("OXILEAN_COMMAND_CENSUS must name the census directory (with 4.3/owned-4.3.tsv)")
    });
    let path = std::path::Path::new(&dir).join("4.3").join("owned-4.3.tsv");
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
    let registry = Registry::all_with_wrapped();
    let spec = PassSpec {
        registry: &registry,
        owner: "4.3",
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

/// **The gate**: every command of task 4.3 in gold, measured.
#[test]
#[ignore = "corpus gate: needs OXILEAN_GOLD_ROOT, OXILEAN_GRAMMAR_ROOT, MATHLIB4_ROOT, OXILEAN_COMMAND_CENSUS"]
fn command_wrapped_gate() {
    pass("command-wrapped", CmdPlant::default()).finish();
}

/// FAULT: the census also owns `scoped[NS] attribute …`.
#[test]
#[ignore = "corpus gate fault: needs the gate's variables"]
fn command_wrapped_fault_census_owns_scoped_attribute() {
    let plant = CmdPlant {
        own_scoped_attribute: true,
        ..CmdPlant::default()
    };
    pass("command-wrapped-fault-census-attribute", plant).assert_caught(&[
        "owned commands",
        "measured commands not in the census list (by origin)",
        gold::table::PINS_MOVED,
    ]);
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

    /// FAULT: the precedence of the left-recursive item of a trailing parser is dropped.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_wrapped_fault_drop_lhs_prec() {
        pass(
            "command-wrapped-fault-lhs-prec",
            with(CommandFault::DropLeftRecPrec),
        )
        .assert_caught(&[
            "lhs_prec differences",
            "tree differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: the kind is built without the current namespace.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_wrapped_fault_kind_namespace() {
        pass(
            "command-wrapped-fault-kind-ns",
            with(CommandFault::KindWithoutNamespace),
        )
        .assert_caught(&[
            "kind differences",
            "tree differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: the first token inside an `optional(…)` part is omitted.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_wrapped_fault_optional_token() {
        pass(
            "command-wrapped-fault-optional-token",
            with(CommandFault::DropOptionalToken),
        )
        .assert_caught(&[
            "tree differences",
            "tokens differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: `scoped[NS]` resolves NS relative to the current namespace.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_wrapped_fault_scoped_ns_relative() {
        pass(
            "command-wrapped-fault-scoped-ns-relative",
            with(CommandFault::ScopedNsRelative),
        )
        .assert_caught(&[
            "decl differences",
            "kind differences",
            "ns differences",
            "tree differences",
            "delta.tok_add differences",
            "delta.akind_add differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: the `(...)` item of `notation3` does not trim the previous string.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_wrapped_fault_notation3_no_trim() {
        pass(
            "command-wrapped-fault-n3-no-trim",
            with(CommandFault::Notation3NoTrim),
        )
        .assert_caught(&["tree differences", gold::table::PINS_MOVED]);
    }

    /// FAULT: the `extBinders` identifier of `notation3` loses its preresolution.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_wrapped_fault_drop_preresolution() {
        pass(
            "command-wrapped-fault-no-preresolution",
            with(CommandFault::DropPreresolution),
        )
        .assert_caught(&[
            "elaboration errors where Lean reported none or wrote records",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: the command after `… in` is elaborated in the outer scope.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_wrapped_fault_in_prefix_ignored() {
        pass(
            "command-wrapped-fault-in-prefix-ignored",
            with(CommandFault::InPrefixIgnored),
        )
        .assert_caught(&[
            "elaboration errors where Lean reported none or wrote records",
            gold::table::PINS_MOVED,
        ]);
    }
}
