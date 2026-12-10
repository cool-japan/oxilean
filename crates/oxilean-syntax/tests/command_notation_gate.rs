//! **The gate of task 4.2 on the corpus**: `macro`, `elab`, `notation`, the mixfix commands,
//! `binder_predicate`, `macro_rules`, `elab_rules` at the top level of a gold file (an `… in`
//! or `scoped[NS]` around one is task 4.3).
//!
//! The pass is `tests/command/pass.rs`: every command whose node kind has a handler of task 4.1
//! or 4.2 runs it from its tree in file order (so the names and constants of `syntax` commands
//! and abbreviations enter the environment of the later commands, as in Lean), and the commands
//! of task 4.2 are measured against Lean's `parser` records (declaration, kind, category, side,
//! precedences, priority, scope and namespace, description, references, first tokens, filing,
//! tokens) and against the table changes of the next record. `macro_rules` and `elab_rules`
//! have no record; their measurement is that the next record shows no change of tokens, kinds or
//! categories.
//!
//! Set aside by origin, counted before the pass (census `4.2/` of the census directory `OXILEAN_COMMAND_CENSUS`):
//! the last command of a file (49: its delta is not observable). The pass writes the measured
//! commands and the last ones by origin (`<name>-owned.list`, `<name>-last-of-file.list`) for the
//! comparison with the census lists.
//!
//! Variables: `OXILEAN_GOLD_ROOT`, `OXILEAN_GRAMMAR_ROOT`, `MATHLIB4_ROOT`,
//! `OXILEAN_SYNTAX_OUT` (output under `command/`). A missing variable fails the gate.

mod command;
mod gold;
#[path = "command/pass.rs"]
mod pass;

use gold::gates::setup;
use gold::table::{write_list, Gate, Table};
use oxilean_syntax::command::Registry;
use pass::{record, run_pass, CmdPlant, PassSpec};

const OUT: &str = "command";

/// The commands of task 4.2 counted by the census before any handler ran
/// (`4.2/owned-4.2.tsv` of the census directory): notation 850, mixfix 366, elab 217, macro 197,
/// macro_rules 111, elab_rules 94, binder_predicate 4.
const CENSUS_OWNED: u64 = 1839;
/// Of them, the last command of its file (`census/setaside-delta-last-of-file.tsv`).
const CENSUS_LAST_OF_FILE: u64 = 49;

/// The pins of the gate's deterministic counts, measured by its first full pass (2026-12-02,
/// logged in the task's progress log); every count not listed is pinned at 0.
/// The owned commands by kind, pinned (W9 instrument 2, K1; the notes of the merged W9a run,
/// `w9-merge-work/out/command/command-notation.summary.json`).
const NAMED: [(&str, u64); 7] = [
    ("owned Lean.Parser.Command.binderPredicate", 4),
    ("owned Lean.Parser.Command.elab", 217),
    ("owned Lean.Parser.Command.elab_rules", 94),
    ("owned Lean.Parser.Command.macro", 197),
    ("owned Lean.Parser.Command.macro_rules", 111),
    ("owned Lean.Parser.Command.mixfix", 366),
    ("owned Lean.Parser.Command.notation", 850),
];

fn pinned(what: &str) -> u64 {
    match what {
        // notation 850 + mixfix 366 + elab 217 + macro 197 + binder_predicate 4.
        "parser compared" | "outcome registered" => 1634,
        // 1839 measured commands less the 49 last of their file.
        "delta compared" => 1790,
        "refs records holding transitive references (dump walker)" => 7,
        "commands equal in every field" => 1839,
        "files" => 919,
        "`… in` around an owned kind (task 4.3)" => 45,
        "contains answers from records of earlier commands of other tasks" => 2,
        // `macro_rules` 111 + `elab_rules` 94.
        "outcome no-parser-effect" => 205,
        _ => 0,
    }
}

fn pass(name: &str, plant: CmdPlant) -> Gate {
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
    let registry = Registry::all_commands();
    let spec = PassSpec {
        registry: &registry,
        owner: "4.2",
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

/// **The gate**: every command of task 4.2 in gold, measured.
#[test]
#[ignore = "corpus gate: needs OXILEAN_GOLD_ROOT, OXILEAN_GRAMMAR_ROOT, MATHLIB4_ROOT"]
fn command_notation_gate() {
    pass("command-notation", CmdPlant::default()).finish();
}

/// FAULT: the census owns the `… in` commands around a kind of task 4.2.
#[test]
#[ignore = "corpus gate fault: needs the gate's variables"]
fn command_notation_fault_census_owns_in() {
    let plant = CmdPlant {
        own_in: true,
        ..CmdPlant::default()
    };
    // Amended after the first run (2026-12-02): the 45 `… in` commands also add 6 last commands
    // of a file by origin (55 for 49).
    pass("command-notation-fault-census-in", plant).assert_caught(&[
        "last commands of a file by origin",
        "owned commands",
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
    fn command_notation_fault_drop_lhs_prec() {
        pass(
            "command-notation-fault-lhs-prec",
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
    fn command_notation_fault_kind_namespace() {
        pass(
            "command-notation-fault-kind-ns",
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
    fn command_notation_fault_optional_token() {
        pass(
            "command-notation-fault-optional-token",
            with(CommandFault::DropOptionalToken),
        )
        // Amended after the first run (2026-12-02): tree 2, tokens 11, and no
        // `delta.tok_add` difference (the omitted tokens were in the table already).
        .assert_caught(&[
            "tree differences",
            "tokens differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: macro arguments are not expanded before `expandMacroArg` looks at them.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_notation_fault_skip_macro_arg_expansion() {
        pass(
            "command-notation-fault-no-arg-expansion",
            with(CommandFault::SkipMacroArgExpansion),
        )
        .assert_caught(&[
            "decl differences",
            "kind differences",
            "tree differences",
            "delta.akind_add differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: the mixfix commands use `prec` for `prec + 1`.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_notation_fault_mixfix_increment() {
        pass(
            "command-notation-fault-mixfix-increment",
            with(CommandFault::MixfixWithoutIncrement),
        )
        .assert_caught(&[
            "lhs_prec differences",
            "tree differences",
            gold::table::PINS_MOVED,
        ]);
    }
}
