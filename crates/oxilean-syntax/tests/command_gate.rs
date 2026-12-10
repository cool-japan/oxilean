//! **The gate of the syntax commands on the corpus** (task 4.1, C-a … C-e).
//!
//! Every command of gold whose node kind has a handler of task 4.1 (`syntax`, the syntax
//! abbreviation, `declare_syntax_cat`; at the top level: an `… in` around one is task 4.3) is
//! elaborated by its handler from its **tree** and the environment before it, as the mode-G
//! driver prepares it (gold's state: the ordered parser state from gold's entries, the
//! tracker's namespace, open declarations and declarations). The outcome is compared with what
//! Lean wrote:
//!
//! * the `parser` record(s) of the command (per-file dump first, else the Mathlib dump):
//!   declaration, kind, category, side, precedence, left precedence, priority, scope and
//!   namespace, description tree, referenced constants, and, through the crate's compiler with
//!   the information algebra over [`command::Overlay`], first tokens, filing and tokens;
//! * the `def` record of an abbreviation, the `category` record of a category;
//! * the table changes the command makes: record `k + 1`'s `tok_add`, `tok_del`, `akind_add`,
//!   `akind_del`, `cat_add`, `cat_del` against the tokens the registrations add to the token
//!   table of the environment before the command, their `category:decl` entries, and the
//!   categories (a scoped registration whose namespace is not active adds nothing).
//!
//! A command the handler does not treat is "not implemented: reason", counted by reason;
//! nothing is skipped. Set aside by origin, listed before the pass: the last command of a file
//! (no next record shows its delta).
//!
//! `env.contains` (kind-name uniqueness) answers from the tracker's declarations (imported
//! modules and the file's named declarations), the constants the handlers produced for the
//! earlier commands, and the declarations of records of **earlier commands of other kinds**
//! (`macro`, `notation`, … generate constants this task does not compute); the answers that
//! needed the last source are counted.
//!
//! The pass itself is `tests/command/pass.rs` (shared with the gates of tasks 4.2-4.5); this
//! gate runs the handlers of task 4.1 and the declaration and `initialize` handlers of task 4.5
//! (the parser-typed definitions of the file, evaluated from their source and given to the
//! overlay: without them 19 commands referring to such a constant were "not implemented").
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

/// Owned commands counted by the census before any handler ran
/// (`4.1/owned-4.1.tsv` of the census directory, `OXILEAN_COMMAND_CENSUS`).
const CENSUS_OWNED: u64 = 460;
/// Of them, the last command of its file (`census/setaside-delta-last-of-file.tsv`).
const CENSUS_LAST_OF_FILE: u64 = 1;

/// The pins of the gate's deterministic counts, measured by the first full pass after the
/// handlers were written (2026-12-02; the pass is logged in the task's progress log).
/// The per-name counts, pinned (W9 instrument 2, K1; the notes of the merged W9a run,
/// `w9-merge-work/out/command/command-syntax.summary.json`): the owned commands by kind.
///
/// Moved by task 4.5 (C-v, logged with old and new values in the task's progress log before
/// the rerun): the 19 commands that were "not implemented: reference to an in-file constant of
/// another task" (16 `syntax`, 3 syntax abbreviations: the parser-typed definitions of
/// `LeanSearchClient.LoogleSyntax`, `Mathlib.Tactic.CrossRefAttribute`, `Mathlib.Tactic.Have`,
/// `Mathlib.Tactic.TFAE` and `ProofWidgets.Data.Html.Jsx`) are measured: the gate runs the
/// declaration handler of task 4.5 too ([`Registry::parser_commands`]), whose evaluated
/// constants the overlay serves.
const NAMED: [(&str, u64); 3] = [
    ("owned Lean.Parser.Command.syntax", 368),
    ("owned Lean.Parser.Command.syntaxAbbrev", 76),
    ("owned Lean.Parser.Command.syntaxCat", 16),
];

fn pinned(what: &str) -> u64 {
    match what {
        // 368 -> 384 (task 4.5: +16 `syntax`)
        "parser compared" => 384,
        // 73 -> 76 (task 4.5: +3 abbreviations)
        "def compared" => 76,
        "category compared" => 16,
        // 440 -> 459 (task 4.5: +19)
        "delta compared" => 459,
        // 8 -> 12 (task 4.5, measured on the C-v rerun and logged: the four `syntax` commands
        // of `LeanSearchClient/LoogleSyntax.lean` (indices 16, 18, 20, 22, rows of
        // `4.5/ni-4.1.tsv`) whose records' `refs` hold the chain loogle_filters > loogle_filter
        // > turnstyle > ascii_turnstile / unicode_turnstile).
        "refs records holding transitive references (dump walker)" => 12,
        // 441 -> 460, 19 -> 0 (task 4.5)
        "commands equal in every field" => 460,
        "commands with a difference or not measured" => 0,
        "files" => 199,
        "`… in` around an owned kind (task 4.3)" => 3,
        // 368 -> 384, 73 -> 76, 19 -> 0 (task 4.5)
        "outcome registered" => 384,
        "outcome no-parser-effect" => 76,
        "outcome not-implemented" => 0,
        "not implemented (total)" => 0,
        _ => 0,
    }
}

fn pass(name: &str, plant: CmdPlant) -> Gate {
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
    let mut registry = Registry::syntax_commands();
    registry.extend(Registry::parser_commands());
    let spec = PassSpec {
        registry: &registry,
        owner: "4.1",
        file_filter: Some(&["Lean.Parser.Command.syntax"]),
        pdef: None,
        observer: None,
    };
    let out = run_pass(&s, &spec, plant, &mut rows, &mut diffs);
    write_list(
        &out_dir,
        &format!("{name}-refs-transitive"),
        &out.transitive_refs,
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

/// **The gate**: every owned command of gold, measured.
#[test]
#[ignore = "corpus gate: needs OXILEAN_GOLD_ROOT, OXILEAN_GRAMMAR_ROOT, MATHLIB4_ROOT"]
fn command_syntax_gate() {
    pass("command-syntax", CmdPlant::default()).finish();
}

// No planted fault `hiding_off` here any more (task 4.5, logged in its progress log): with the
// declaration handler in the registry, every constant of the file a command names is the
// handler's, which the overlay serves before it asks whether a file constant is hidden; turning
// the hiding off changes no check (first run after C-v: no failed check). The same holds for the
// gate of task 4.4.

/// FAULT: the census owns the `… in` commands around an owned kind.
#[test]
#[ignore = "corpus gate fault: needs the gate's variables"]
fn command_fault_census_owns_in() {
    let plant = CmdPlant {
        own_in: true,
        ..CmdPlant::default()
    };
    pass("command-fault-census-in", plant)
        .assert_caught(&["owned commands", gold::table::PINS_MOVED]);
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

    /// FAULT: the precedence of the left-recursive item is dropped.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_fault_drop_lhs_prec() {
        pass(
            "command-fault-lhs-prec",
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
    fn command_fault_kind_namespace() {
        pass(
            "command-fault-kind-ns",
            with(CommandFault::KindWithoutNamespace),
        )
        .assert_caught(&[
            "kind differences",
            "tree differences",
            gold::table::PINS_MOVED,
        ]);
    }

    /// FAULT: a token of an optional part is omitted.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_fault_optional_token() {
        pass(
            "command-fault-optional-token",
            with(CommandFault::DropOptionalToken),
        )
        .assert_caught(&[
            "tree differences",
            "tokens differences",
            // abbreviations use `optional` too; a lost token is not added to the table
            "def.tree differences",
            "delta.tok_add differences",
            gold::table::PINS_MOVED,
        ]);
    }
}
