//! **The gate of phase 4 as a whole** (G-x): one pass with every handler of tasks 4.1-4.5
//! ([`Registry::all_with_parser`]) over every command of the five censuses.
//!
//! The pass is `tests/command/pass.rs`: every command whose kind has a handler runs it from its
//! tree in file order (as the mode-G driver prepares it), and the commands the censuses own are
//! measured against Lean's records (by origin: the union of `4.1/owned-4.1.tsv` …
//! `4.5/owned-4.5.tsv` of `OXILEAN_COMMAND_CENSUS`, written before any handler ran; no command
//! is owned by two tasks). The numbers are reported per task (the census list a command comes
//! from) and in total; `macro_rules` and `elab_rules` (rules for syntax another command
//! declared: no parser effect) are counted apart by kind, through the wrappers.
//!
//! Set aside by origin, listed before the pass: the last command of a file (the union of the
//! five `setaside-delta-last-of-file.tsv` lists: no next record shows its delta).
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
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const OUT: &str = "command";

/// The tasks, their census sizes and the outcomes their own gates measure (written before the
/// pass from the censuses and the gates of each task): (task, owned, last of file, registered,
/// no parser effect).
const TASKS: [(&str, u64, u64, u64, u64); 5] = [
    // syntax 368 + syntaxCat 16 registered; 76 abbreviations (task 4.5 made the 19
    // not-implemented ones measurable).
    ("4.1", 460, 1, 384, 76),
    // notation 850, mixfix 366, elab 217, macro 197, binder_predicate 4; macro_rules 111 and
    // elab_rules 94 without parser effect.
    ("4.2", 1839, 49, 1634, 205),
    // `… in` around elab_rules (8) and macro_rules (3) without parser effect.
    ("4.3", 552, 9, 541, 11),
    ("4.4", 36, 1, 36, 0),
    // 11 parser attributes; 33 definitions and 2 `initialize`.
    ("4.5", 46, 0, 11, 35),
];
const CENSUS_OWNED: u64 = 460 + 1839 + 552 + 36 + 46;
const CENSUS_LAST_OF_FILE: u64 = 1 + 49 + 9 + 1;

/// `macro_rules` and `elab_rules`, through the wrappers: 111 + 3 (`… in`) and 94 + 8.
const RULES: [(&str, u64); 2] = [
    ("Lean.Parser.Command.macro_rules", 114),
    ("Lean.Parser.Command.elab_rules", 102),
];

/// Owned commands by kind (the top-level kind), the sums of the tasks' own pins.
const NAMED: [(&str, u64); 21] = [
    ("owned Lean.Parser.Command.syntax", 368),
    ("owned Lean.Parser.Command.syntaxAbbrev", 76),
    ("owned Lean.Parser.Command.syntaxCat", 16),
    ("owned Lean.Parser.Command.binderPredicate", 4),
    ("owned Lean.Parser.Command.elab", 217),
    ("owned Lean.Parser.Command.elab_rules", 94),
    ("owned Lean.Parser.Command.macro", 197),
    ("owned Lean.Parser.Command.macro_rules", 111),
    ("owned Lean.Parser.Command.mixfix", 366),
    ("owned Lean.Parser.Command.notation", 850),
    ("owned Lean.Parser.Command.in", 58),
    ("owned Mathlib.Notation3.notation3", 181),
    ("owned Mathlib.Tactic.scopedNS", 313),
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
    ("owned Lean.Parser.Command.declaration", 44),
    ("owned Lean.Parser.Command.initialize", 2),
];

/// The pins of the totals: the sums of the tasks' own pins and the counts of the census lists
/// (the files of the union), written before the first run; the answers of `contains` from
/// records were predicted (0). The first run (2026-12-03) measured every one of them as written.
fn pinned(what: &str) -> u64 {
    match what {
        // 384 + 1634 + 541 + 79 + 11
        "parser compared" => 2649,
        // the abbreviations of task 4.1
        "def compared" => 76,
        "category compared" => 16,
        "delta compared" => CENSUS_OWNED - CENSUS_LAST_OF_FILE,
        // 12 (4.1, after task 4.5 made the 19 measurable) + 7 (4.2)
        "refs records holding transitive references (dump walker)" => 19,
        "commands equal in every field" => CENSUS_OWNED,
        "files" => UNION_FILES,
        "outcome registered" => 384 + 1634 + 541 + 36 + 11,
        "outcome no-parser-effect" => 76 + 205 + 11 + 35,
        "contains answers from records of earlier commands of other tasks" => CONTAINS_FROM_RECORDS,
        _ => 0,
    }
}

/// The files holding a census command (the census lists, counted before the pass).
const UNION_FILES: u64 = 1180;
/// `env.contains` answers that needed the records of earlier commands no handler treats:
/// predicted 0 before the first run (every declaration and every syntax-defining command has a
/// handler here; the gate of task 4.2, without the declaration handler, pins 2); measured 0 by
/// the first run (2026-12-03, logged).
const CONTAINS_FROM_RECORDS: u64 = 0;
/// The parser-typed constants of the census (`4.5/parser-typed.tsv`): all 11 files declaring
/// them hold a census command, so the pass reads them all.
const CENSUS_PARSER_TYPED: u64 = 44;

fn census_dir() -> std::path::PathBuf {
    let dir = std::env::var("OXILEAN_COMMAND_CENSUS").unwrap_or_else(|_| {
        panic!("OXILEAN_COMMAND_CENSUS must name the census directory (with 4.1/ … 4.5/)")
    });
    std::path::PathBuf::from(dir)
}

/// `file<TAB>index` of the rows of a census table (comment lines and the header skipped).
fn census_origins(rel: &str) -> Vec<String> {
    let path = census_dir().join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("key\t"))
        .map(|l| {
            let mut f = l.split('\t');
            format!("{}\t{}", f.next().unwrap_or(""), f.next().unwrap_or(""))
        })
        .collect()
}

fn census_not_computable() -> HashSet<(String, String)> {
    let path = census_dir()
        .join("4.5")
        .join("not-computable-before-measuring.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .skip(1)
        .map(|l| {
            let mut f = l.split('\t');
            (
                f.next().unwrap_or("").to_owned(),
                f.next().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

/// The checks per task and per rule kind.
fn record_tasks(gate: &mut Gate, out: &PassOut, task_of: &HashMap<String, &'static str>) {
    let mut owned: BTreeMap<&str, u64> = BTreeMap::new();
    let mut equal: BTreeMap<&str, u64> = BTreeMap::new();
    let mut outcomes: BTreeMap<(&str, &str), u64> = BTreeMap::new();
    let mut rules: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut unknown = 0u64;
    for m in &out.measured_cmds {
        let Some(&task) = task_of.get(&m.origin) else {
            unknown += 1;
            continue;
        };
        *owned.entry(task).or_insert(0) += 1;
        if m.equal {
            *equal.entry(task).or_insert(0) += 1;
        }
        *outcomes.entry((task, m.outcome)).or_insert(0) += 1;
        if RULES.iter().any(|(k, _)| *k == m.inner_kind) {
            let e = rules.entry(m.inner_kind.clone()).or_insert((0, 0));
            e.0 += 1;
            if m.equal {
                e.1 += 1;
            }
        }
    }
    gate.expect("measured commands of no census", 0, unknown);
    for (task, n, _, registered, no_effect) in TASKS {
        gate.expect(
            &format!("task {task}: owned commands"),
            n,
            owned.get(task).copied().unwrap_or(0),
        );
        gate.expect(
            &format!("task {task}: commands equal in every field"),
            n,
            equal.get(task).copied().unwrap_or(0),
        );
        for (label, want) in [
            ("registered", registered),
            ("no-parser-effect", no_effect),
            ("not-implemented", 0),
            ("elab-error", 0),
        ] {
            gate.expect(
                &format!("task {task}: outcome {label}"),
                want,
                outcomes.get(&(task, label)).copied().unwrap_or(0),
            );
        }
    }
    for (kind, n) in RULES {
        let (measured, eq) = rules.get(kind).copied().unwrap_or((0, 0));
        gate.expect(
            &format!("{kind} (through the wrappers): measured"),
            n,
            measured,
        );
        gate.expect(&format!("{kind} (through the wrappers): equal"), n, eq);
    }
    // Task 4.5's own records.
    let t = &out.tally;
    for f in PDEF_FIELDS.iter().chain(ALIAS_FIELDS.iter()) {
        gate.expect(
            &format!("{f} differences"),
            0,
            t.differ.get(*f).copied().unwrap_or(0),
        );
    }
    // Every field of the 33 `def` records (a field listed as not computable is counted
    // apart) and of the 2 `alias` records.
    for f in PDEF_FIELDS {
        let skipped = out.not_computable.iter().filter(|x| x.ends_with(f)).count() as u64;
        gate.expect(
            &format!("def records compared ({f}, task 4.5)"),
            33,
            t.compared.get(f).copied().unwrap_or(0) + skipped,
        );
    }
    for f in ALIAS_FIELDS {
        gate.expect(
            &format!("alias records compared ({f}, task 4.5)"),
            2,
            t.compared.get(f).copied().unwrap_or(0),
        );
    }
    gate.expect(
        "fields not computed (listed before the first run)",
        1,
        out.not_computable.len() as u64,
    );
    gate.expect(
        "aliases in force in their declaring file",
        0,
        out.in_file_aliases,
    );
    // The classification of the declarations of the files read (the gate of task 4.5 makes it
    // over every file of gold).
    let found: BTreeSet<String> = out.pdef_found.iter().cloned().collect();
    let expected = census_parser_typed();
    gate.expect(
        "parser-typed constants found by the handler",
        CENSUS_PARSER_TYPED,
        found.len() as u64,
    );
    gate.expect(
        "parser-typed constants found that the census does not list",
        0,
        found.difference(&expected).count() as u64,
    );
    gate.expect(
        "census parser-typed constants the handler did not find",
        0,
        expected.difference(&found).count() as u64,
    );
    gate.expect(
        "declarations left undecided (not implemented or error)",
        0,
        out.pdef_undecided.len() as u64,
    );
    for u in out.pdef_undecided.iter().take(200) {
        gate.sample(format!("undecided\t{u}"));
    }
}

/// `file<TAB>index<TAB>name` of the census's parser-typed constants (`4.5/parser-typed.tsv`:
/// name, module, key, i, …).
fn census_parser_typed() -> BTreeSet<String> {
    let path = census_dir().join("4.5").join("parser-typed.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .skip(1)
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let col = |i: usize| f.get(i).copied().unwrap_or("");
            format!("{}\t{}\t{}", col(2), col(3), col(0))
        })
        .collect()
}

fn pass(name: &str, plant: CmdPlant) -> Gate {
    let s = setup();
    let out_dir = gold::out_dir(OUT);
    let mut gate = Gate::start(&out_dir, name);
    let mut task_of: HashMap<String, &'static str> = HashMap::new();
    let mut doubly = 0u64;
    for (task, n, _, _, _) in TASKS {
        let list = census_origins(&format!("{task}/owned-{task}.tsv"));
        gate.expect(&format!("task {task}: census list"), n, list.len() as u64);
        for o in list {
            if task_of.insert(o, task).is_some() {
                doubly += 1;
            }
        }
    }
    gate.expect("census commands owned by two tasks", 0, doubly);
    let mut last: BTreeSet<String> = BTreeSet::new();
    for (task, _, n, _, _) in TASKS {
        let list = census_origins(&format!("{task}/setaside-delta-last-of-file.tsv"));
        gate.expect(
            &format!("task {task}: set aside (last of file)"),
            n,
            list.len() as u64,
        );
        last.extend(list);
    }
    let last_list: Vec<String> = last.iter().cloned().collect();
    let last_path = write_list(
        &out_dir,
        &format!("{name}-setaside-last-of-file"),
        &last_list,
    );
    gate.exceptions(
        &last_path,
        last_list.len(),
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
        measured: task_of.keys().cloned().collect(),
        not_computable: census_not_computable(),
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
    let measured_last: BTreeSet<String> = out.last_origins.iter().cloned().collect();
    gate.expect(
        "last commands of a file not in the set-aside lists",
        0,
        measured_last.difference(&last).count() as u64,
    );
    write_list(&out_dir, &format!("{name}-owned"), &out.owned_origins);
    let per_cmd: Vec<String> = out
        .measured_cmds
        .iter()
        .map(|m| {
            format!(
                "{}\t{}\t{}\t{}\t{}",
                m.origin,
                task_of.get(&m.origin).copied().unwrap_or("-"),
                m.inner_kind,
                m.outcome,
                if m.equal { "equal" } else { "differs" }
            )
        })
        .collect();
    write_list(&out_dir, &format!("{name}-commands"), &per_cmd);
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
    record_tasks(&mut gate, &out, &task_of);
    gate
}

/// **The gate**: every census command of phase 4, measured in one pass with every handler.
#[test]
#[ignore = "corpus gate: needs OXILEAN_GOLD_ROOT, OXILEAN_GRAMMAR_ROOT, MATHLIB4_ROOT, OXILEAN_COMMAND_CENSUS"]
fn command_all_gate() {
    pass("command-all", CmdPlant::default()).finish();
}

#[cfg(feature = "instrument-faults")]
mod faults {
    use super::*;
    use oxilean_syntax::command::CommandFault;

    /// FAULT: `leading_parser` without its `withAntiquot`: the def records of task 4.5 and the
    /// parsers its attributes register differ (written before the first run of the pass with
    /// the fault: the fields of the task's own fault and the task's count of equal commands),
    /// and so do the `syntax` commands of task 4.1 naming a `leading_parser` constant of their
    /// file (`Mathlib/Tactic/TFAE.lean` 22 and 48, `Mathlib/Tactic/Have.lean` 7-9: their
    /// records' `tokens` list the antiquotations' `$ $ _ ( ) :`), added before the first run.
    #[test]
    #[ignore = "corpus gate fault: needs the gate's variables"]
    fn command_all_fault_drop_antiquot() {
        pass(
            "command-all-fault-drop-antiquot",
            CmdPlant {
                fault: Some(CommandFault::PdefDropAntiquot),
                ..CmdPlant::default()
            },
        )
        .assert_caught(&[
            "first_tokens differences",
            "pdef.body differences",
            "pdef.refs differences",
            "refs differences",
            "tokens differences",
            "tree differences",
            "task 4.1: commands equal in every field",
            "task 4.5: commands equal in every field",
            gold::table::PINS_MOVED,
        ]);
    }
}
