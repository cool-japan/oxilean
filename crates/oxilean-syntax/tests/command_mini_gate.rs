//! **The command side's corpus pass on the mini corpus** (adopted from verifier 1 of W9,
//! `w9c-real`, by the W9 gatekeeper's fix GK-6; an asserting gate since).
//!
//! The fixture harness (`tests/command_study.rs`) cannot measure tasks 4.3 and 4.5 (its
//! environment elaborates no scope commands and knows no signatures). This gate runs the pass of
//! the corpus gates (`tests/command/pass.rs`, the one `command_all_gate` runs, with the
//! environment model of mode G) over a gold-format root built from the fixtures
//! `tests/fixtures/w9c/study/` (42 files written as toolchain-only Lean, their `gold.jsonl` and
//! per-file grammar dumps made by real Lean): `OXILEAN_GOLD_ROOT` holds the `gold.jsonl` files at
//! the top level (key = the file name), `OXILEAN_GRAMMAR_ROOT` is the grammar dump `grammar-v2`
//! with the per-file dumps as `local/packages/<id>.jsonl`, `MATHLIB4_ROOT` holds the sources as
//! `.lake/packages/<id>.lean`. The corpus side builds the three (`gate-data/w9c/bin/mini.sh`;
//! the variables: `gate-data/w9c/bin/mini_env.sh`; see `gate-data/README.md`). Every command of
//! every file is measured, with `Registry::all_with_parser()`.
//!
//! # The gate ([`mini_corpus_gate`])
//!
//! * expectations: the files ([`FILES`]), the measured commands ([`OWNED`]), no elaboration error
//!   where Lean reported none (`elab disagree` 0), and the list of differences: every measured
//!   command that is not equal to Lean is listed in `not-equal.tsv` beside the gold root
//!   (`OXILEAN_GOLD_ROOT/../not-equal.tsv`: file, index, kind, outcome, reason, cause), every
//!   listed command is measured not equal, its kind and outcome are the measured ones, and no
//!   cause is `unknown`;
//! * pins ([`pinned`]): the equal commands, the outcomes by label, the record shapes, the
//!   undecided parser-typed declarations and the listed commands by cause.
//!
//! [`mini_corpus_hiding_off`] (the planted switch `CmdPlant.hiding_off`, the overlay serving the
//! file's own constants from the dump layer): the commands whose outcome or equality changes
//! against the run without it are exactly [`HIDING_OFF_CHANGES`].
//!
//! Output (under `OXILEAN_SYNTAX_OUT/<run>/`): `w9c-files.tsv`, `w9c-differences.tsv`,
//! `w9c-not-equal.tsv` (the measured list, in the layout of `not-equal.tsv`) and the gate's
//! summary.

mod command;
mod gold;
#[path = "command/pass.rs"]
mod pass;

use gold::reader::corpus_files;
use gold::table::{Gate, Table};
use oxilean_syntax::command::Registry;
use pass::{run_pass, CmdPlant, PassOut, PassSpec, PdefSpec};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Files of the mini corpus.
pub const FILES: u64 = 42;
/// Commands measured (every command of every file).
pub const OWNED: u64 = 1_357;

/// The pinned numbers of the gate (first asserting run, w9c-fixes, 2026-12-06, after the fixes
/// GK-3 and GK-10; logged in `handover/w9c-fixes.PROGRESS.md`).
pub mod pinned {
    /// Commands equal to Lean in every field. (1,264 until W11 S2b entry 6: `syntax "use10 "
    /// pd10 : term`, `w9c_c06_pdef.lean` #24, registers as in real Lean's gold since the handler
    /// of declarations evaluates `def pd10 : ParserDescr := ParserDescr.node …`, #23.)
    pub const EQUAL: u64 = 1_265;
    /// Outcomes by label (since GK-10 a `syntax` with a scoped attribute outside a namespace
    /// is `no-parser-effect` with Lean's error, as Lean keeps the declaration: 9 commands moved
    /// from `registered`).
    pub const OUTCOMES: [(&str, u64); 4] = [
        ("elab-error", 11),
        ("no-parser-effect", 982),
        ("not-implemented", 90),
        ("registered", 274),
    ];
    /// Record shapes: `w9c_c05_scoped.lean` #28 (the records of two commands on one line,
    /// attributed by line) and `w9c_h03_prelude.lean` #4 (a `syntax` in a `prelude` file: Lean
    /// reports ``Unknown constant `Lean.ParserDescr` `` and writes no record, an open point of
    /// w9c-fixes; the last command of its file, so no table delta shows it: since w9c-fixes the
    /// pass compares it as the field `lean_error`, and it is listed).
    pub const RECORD_SHAPE: [(&str, u64); 2] = [
        ("no parser record for a registration", 2),
        ("parser records 0 vs registrations 1", 2),
    ];
    /// Parser-typed declarations the handler left undecided: `pd11`
    /// (`leading_parser:max`; the types of the toolchain's constants that are not scalars are
    /// not in the grammar dump).
    pub const PDEF_UNDECIDED: u64 = 1;
    /// Listed commands by cause.
    pub const CAUSES: [(&str, u64); 8] = [
        (
            "command defined in the file by a macro, elab or notation (its expansion is not run by the pass)",
            5,
        ),
        (
            "command of a toolchain macro without a handler (its expansion is not run by the pass)",
            1,
        ),
        (
            "command without a parser effect outside the registry (no handler)",
            15,
        ),
        (
            "records attributed by line: two commands on one line exchange records (W9C-R7)",
            1,
        ),
        (
            "reference to an in-file parser-typed constant the handler leaves undecided (pd10: a term of ParserDescr constructors; pd11: see its declaration)",
            1,
        ),
        (
            "registered where Lean reported an error and wrote no record (a syntax command in a prelude file: Lean reports Unknown constant Lean.ParserDescr; open point of w9c-fixes)",
            1,
        ),
        (
            "scope or file command: no handler in the registry (the driver of mode G elaborates it)",
            67,
        ),
        (
            "type of a toolchain constant that is not a scalar is unknown (pd11: max is Max.max; Lean: Application type mismatch)",
            1,
        ),
    ];
}

/// The commands (`file<TAB>index`) whose outcome or equality the switch `hiding_off` changes:
/// the `syntax` command #27 that uses the file's own parser-typed constant `pd11` (served from
/// the dump layer, it registers; without the switch the overlay hides it and the command is not
/// implemented). The gatekeeper's prediction (GK-6) named #24 (`pd10`) too and the first run
/// confirmed both; since W11 S2b entry 6 `pd10` is the handler's own evaluated constant, so the
/// switch no longer changes #24.
pub const HIDING_OFF_CHANGES: [&str; 1] = ["w9c_c06_pdef.lean\t27"];

/// One measured run: the pass's output and the measured commands by origin.
struct Run {
    out: PassOut,
    /// By origin: (kind, outcome, equal, reason).
    commands: BTreeMap<String, (String, String, bool, String)>,
}

fn run(plant: CmdPlant, sub: &str) -> (Run, std::path::PathBuf, std::path::PathBuf) {
    let s = gold::gates::setup();
    let out_dir = gold::out_dir(sub);
    let mut rows = Table::create(&out_dir, "w9c-files", &["file", "owned", "equal"]);
    let mut diffs = Table::create(
        &out_dir,
        "w9c-differences",
        &["file", "i", "line", "field", "lean", "ours"],
    );
    let mut measured = HashSet::new();
    for path in corpus_files(&s.gold_root) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let key = format!(
            "{}.lean",
            path.strip_prefix(&s.gold_root)
                .map(|p| p.to_string_lossy().trim_end_matches(".jsonl").to_owned())
                .unwrap_or_default()
        );
        for j in 0..text.lines().count().saturating_sub(1) {
            measured.insert(format!("{key}\t{j}"));
        }
    }
    let registry = Registry::all_with_parser();
    let pdef = PdefSpec {
        measured,
        not_computable: HashSet::new(),
        every_file: false,
    };
    let spec = PassSpec {
        registry: &registry,
        owner: "all",
        file_filter: None,
        pdef: Some(&pdef),
        observer: None,
    };
    let out = run_pass(&s, &spec, plant, &mut rows, &mut diffs);
    let commands = out
        .measured_cmds
        .iter()
        .map(|m| {
            (
                m.origin.clone(),
                (
                    m.inner_kind.clone(),
                    m.outcome.to_owned(),
                    m.equal,
                    m.detail.clone(),
                ),
            )
        })
        .collect();
    (Run { out, commands }, out_dir, s.gold_root.clone())
}

/// The listed differences: origin → (kind, outcome, cause).
fn read_list(gold_root: &std::path::Path) -> BTreeMap<String, (String, String, String)> {
    let path = gold_root
        .parent()
        .map(|p| p.join("not-equal.tsv"))
        .unwrap_or_else(|| panic!("{}: no parent directory", gold_root.display()));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e} (the listed differences)", path.display()));
    let mut lines = text.lines();
    let header = lines.next().unwrap_or_default();
    assert_eq!(
        header,
        "file\ti\tkind\toutcome\treason\tcause",
        "{}: header",
        path.display()
    );
    lines
        .filter(|l| !l.is_empty())
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            assert_eq!(c.len(), 6, "{}: {l:?}", path.display());
            (
                format!("{}\t{}", c[0], c[1]),
                (c[2].to_owned(), c[3].to_owned(), c[5].to_owned()),
            )
        })
        .collect()
}

fn pin_map(gate: &mut Gate, what: &str, pins: &[(&str, u64)], measured: &BTreeMap<String, u64>) {
    let mut keys: BTreeSet<String> = pins.iter().map(|(k, _)| (*k).to_owned()).collect();
    keys.extend(measured.keys().cloned());
    for k in keys {
        let pin = pins.iter().find(|(p, _)| *p == k).map_or(0, |(_, n)| *n);
        gate.pin(
            &format!("{what}: {k}"),
            pin,
            measured.get(&k).copied().unwrap_or(0),
        );
    }
}

#[test]
#[ignore = "reads the mini corpus of OXILEAN_GOLD_ROOT / OXILEAN_GRAMMAR_ROOT / MATHLIB4_ROOT / OXILEAN_MODORDER_ROOT (gate-data/w9c/bin/mini_env.sh)"]
fn mini_corpus_gate() {
    let (r, out_dir, gold_root) = run(CmdPlant::default(), "w9c-mini");
    let t = &r.out.tally;
    let mut gate = Gate::start(&out_dir, "w9c-mini");
    gate.expect("mini: files", FILES, r.out.files);
    gate.expect("mini: commands measured", OWNED, t.owned);
    gate.expect(
        "mini: elaboration errors where Lean reported none",
        0,
        t.elab_disagree,
    );
    let list = read_list(&gold_root);
    let mut written = Table::create(
        &out_dir,
        "w9c-not-equal",
        &["file", "i", "kind", "outcome", "reason", "cause"],
    );
    let mut unlisted = 0;
    let mut wrong_row = 0;
    let mut causes: BTreeMap<String, u64> = BTreeMap::new();
    for (origin, (kind, outcome, equal, reason)) in &r.commands {
        if *equal {
            continue;
        }
        let cause = match list.get(origin) {
            None => {
                unlisted += 1;
                gate.note(format!("NOT LISTED\t{origin}\t{kind}\t{outcome}\t{reason}"));
                "unknown".to_owned()
            }
            Some((k, o, cause)) => {
                if k != kind || o != outcome {
                    wrong_row += 1;
                    gate.note(format!(
                        "LISTED OTHERWISE\t{origin}\tlisted {k} {o}\tmeasured {kind} {outcome}"
                    ));
                }
                cause.clone()
            }
        };
        *causes.entry(cause.clone()).or_default() += 1;
        let mut cells: Vec<String> = origin.split('\t').map(str::to_owned).collect();
        cells.extend([kind.clone(), outcome.clone(), reason.clone(), cause]);
        written.row(&cells);
    }
    let not_measured = list
        .keys()
        .filter(|o| r.commands.get(*o).is_none_or(|c| c.2))
        .inspect(|o| gate.note(format!("LISTED, NOT MEASURED NOT EQUAL\t{o}")))
        .count() as u64;
    gate.expect(
        "mini: commands not equal to Lean and not listed",
        0,
        unlisted,
    );
    gate.expect(
        "mini: listed commands not measured as not equal",
        0,
        not_measured,
    );
    gate.expect(
        "mini: listed commands with another kind or outcome",
        0,
        wrong_row,
    );
    gate.expect(
        "mini: listed commands with the cause unknown",
        0,
        list.values().filter(|(_, _, c)| c == "unknown").count() as u64,
    );
    gate.pin(
        "mini: commands equal to Lean",
        pinned::EQUAL,
        t.commands_equal,
    );
    pin_map(&mut gate, "mini outcome", &pinned::OUTCOMES, &t.outcomes);
    pin_map(
        &mut gate,
        "mini record shape",
        &pinned::RECORD_SHAPE,
        &t.record_shape,
    );
    gate.pin(
        "mini: parser-typed declarations undecided",
        pinned::PDEF_UNDECIDED,
        r.out.pdef_undecided.len() as u64,
    );
    pin_map(&mut gate, "mini not equal, cause", &pinned::CAUSES, &causes);
    for sample in &t.samples {
        gate.note(format!("mini sample\t{sample}"));
    }
    gate.note(format!("mini: differ by field {:?}", t.differ));
    gate.note(format!("mini: not implemented {:?}", t.not_implemented));
    gate.note(format!("mini: elab errors {:?}", t.elab_errors));
    gate.note(format!(
        "mini: elab agree {}; deltas {} not observable {}; defs not dumped {}",
        t.elab_agree, t.delta_compared, t.delta_not_observable, t.def_not_dumped
    ));
    gate.note(format!(
        "mini: pdef found {}, undecided {:?}",
        r.out.pdef_found.len(),
        r.out.pdef_undecided
    ));
    gate.finish();
}

/// The switch `CmdPlant.hiding_off` (the overlay serves the file's own constants from the dump
/// layer instead of hiding them until their declaring command): run beside the run without
/// it; the commands that change are exactly [`HIDING_OFF_CHANGES`].
#[test]
#[ignore = "reads the mini corpus (see mini_corpus_gate)"]
fn mini_corpus_hiding_off() {
    let (base, _, _) = run(CmdPlant::default(), "w9c-mini-base");
    let plant = CmdPlant {
        hiding_off: true,
        ..CmdPlant::default()
    };
    let (off, out_dir, _) = run(plant, "w9c-mini-hiding-off");
    let mut gate = Gate::start(&out_dir, "w9c-mini-hiding-off");
    let mut changed: BTreeSet<String> = BTreeSet::new();
    for (origin, b) in &base.commands {
        match off.commands.get(origin) {
            Some(o) if o.1 == b.1 && o.2 == b.2 => {}
            Some(o) => {
                gate.note(format!(
                    "CHANGED\t{origin}\t{} {} -> {} {} ({})",
                    b.1, b.2, o.1, o.2, o.3
                ));
                changed.insert(origin.clone());
            }
            None => {
                gate.note(format!("MISSING\t{origin}"));
                changed.insert(origin.clone());
            }
        }
    }
    let expected: BTreeSet<String> = HIDING_OFF_CHANGES.iter().map(|o| (*o).to_owned()).collect();
    gate.expect(
        "hiding off: changed commands not expected",
        0,
        changed.difference(&expected).count() as u64,
    );
    gate.expect(
        "hiding off: expected commands that did not change",
        0,
        expected.difference(&changed).count() as u64,
    );
    gate.expect(
        "hiding off: commands measured",
        base.commands.len() as u64,
        off.commands.len() as u64,
    );
    gate.finish();
}
