//! **The unit oracles of the engine** (phase 3a, gate G-a): every primitive of phase 3a against
//! real Lean, through the engine algebra.
//!
//! `tests/fixtures/engine/engine_prims.lean` (toolchain only, generated from the cases of
//! `tests/engine/cases.rs`) runs each case with `ParserFn.run` and prints its final state;
//! `engine_prims.out` is that output (`LEAN_BACKTRACE=0 lean-guarded.sh engine_prims.lean`,
//! both streams: the `R` lines, then the other lines, each group in Lean's order). Each case is
//! evaluated here with the compiler of the shipped toolchain grammar and
//! [`oxilean_syntax::engine::EngineAlgebra`] (so the wiring from the grammar's records to the
//! engine's functions is under test too) and run on the same input.
//!
//! * `program_is_current`: the stored program is what the cases generate.
//! * `oracles_agree`: every case gives Lean's line exactly (success or failure, position,
//!   `lhsPrec`, error text, stack as canonical trees, source information of every leaf,
//!   recovered errors), except the cases that reach a primitive phase 3a does not implement,
//!   which must give the named gap (and no other case may). Writes the per-primitive line
//!   counts to `OXILEAN_SYNTAX_OUT` when it is set.
//! * `every_primitive_of_3a_has_lines`: each primitive the table calls implemented or partial,
//!   and each `Native` one whose registry native is ported (W10: `Command.commentBody`,
//!   `Command.docCommentOpen`; since the merge of `interp`, `interpolatedStrNoAntiquot`), has at
//!   least one case (here or among the quotation oracles of phase 3c; a `Native` row also among
//!   the cases of its family's native oracles, `tests/fixtures/native/<family>/<step>/`).
//! * `program_writes` (ignored; `OXILEAN_SYNTAX_OUT`): writes the program there, for the person
//!   who changes the cases.
//! * `oracle_regenerates` (`OXILEAN_LEAN_BIN`; skipped without it, the crate's convention for
//!   regeneration tests since W9 instrument 2, K1): real Lean prints the stored output again.

mod common;
#[path = "engine/mod.rs"]
mod engine;

use engine::cases::CASES;
use engine::lean::program;
use engine::oracle::{decode_line, run_case, verdicts, Verdict, ORACLE_OUT};
use oxilean_syntax::engine::{PrimitiveStatus, PRIMITIVES};
use oxilean_syntax::native::registry;
use std::collections::{BTreeMap, BTreeSet};

const PROGRAM: &str = include_str!("fixtures/engine/engine_prims.lean");

/// The cases that reach a primitive the engine does not implement, with the gap's name (written
/// before the first run; phase 3a's two `categoryParser` cases are implemented since 3b and
/// now give Lean's line; `cat-antiquot`, the category antiquotation, since 3c).
/// Since the merge of the native family `verso` (2026-12-08) none: `doc-verso` stopped at the
/// gap of `Lean.Parser.Command.versoCommentBody` until then and gives Lean's line now (302 of
/// 302 identical, measured at that merge).
const GAP_CASES: &[(&str, &str)] = &[];

#[test]
fn program_is_current() {
    assert!(
        PROGRAM == program(),
        "tests/fixtures/engine/engine_prims.lean is not what the cases generate (run the ignored \
         test program_writes and copy the file)"
    );
}

#[test]
fn oracles_agree() {
    let mut differences = Vec::new();
    let mut gaps = BTreeMap::new();
    let mut identical = 0usize;
    for (case, verdict) in verdicts() {
        match verdict {
            Verdict::Identical => identical += 1,
            Verdict::NotImplemented(name) => {
                gaps.insert(case.id, name);
            }
            Verdict::Different(ours, lean) => differences.push(format!(
                "{}:\n  ours: {}\n  lean: {}",
                case.id,
                decode_line(&ours),
                decode_line(&lean)
            )),
            Verdict::Broken(e) => differences.push(format!("{}: {e}", case.id)),
        }
    }
    let want: BTreeMap<&str, String> = GAP_CASES
        .iter()
        .map(|(id, name)| (*id, (*name).to_owned()))
        .collect();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for case in CASES {
        for prim in case.prims {
            *counts.entry(prim).or_default() += 1;
        }
    }
    let table: String = counts
        .iter()
        .map(|(prim, n)| format!("{prim}\t{n}\n"))
        .collect();
    if let Some(dir) = std::env::var_os("OXILEAN_SYNTAX_OUT") {
        let path = std::path::Path::new(&dir).join("engine_oracle_lines.tsv");
        std::fs::write(&path, &table).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
    eprintln!(
        "engine oracles: {} cases, {identical} identical, {} not implemented, {} different",
        CASES.len(),
        gaps.len(),
        differences.len()
    );
    // What Lean prints on standard error (panics of `SyntaxStack.back`, `dbg_trace`) comes
    // after the `R` lines, in the order of the cases: compared exactly with what the engine
    // records in `lean_stderr`, case after case.
    let lean_stderr: Vec<&str> = ORACLE_OUT
        .lines()
        .filter(|l| !l.starts_with("R\t"))
        .collect();
    let ours = verdicts_stderr();
    let ours: Vec<&str> = ours.iter().flat_map(|e| e.lines()).collect();
    assert_eq!(
        ours, lean_stderr,
        "the engine's record of Lean's standard error differs"
    );
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(gaps, want, "the cases with a gap are not the listed ones");
    assert_eq!(
        ORACLE_OUT.lines().filter(|l| l.starts_with("R\t")).count(),
        CASES.len(),
        "one Lean line per case"
    );
}

/// What the engine records for Lean's standard error over all cases (except the gap cases).
fn verdicts_stderr() -> Vec<String> {
    CASES
        .iter()
        .filter(|c| !GAP_CASES.iter().any(|(id, _)| *id == c.id))
        .filter_map(|c| run_case(c).ok())
        .flat_map(|s| s.lean_stderr)
        .collect()
}

/// The Lean names of the primitives the cases name (`Lean.Parser.` added unless the name is
/// already a full private name).
fn full(prim: &str) -> String {
    if prim.starts_with('_') {
        prim.to_owned()
    } else {
        format!("Lean.Parser.{prim}")
    }
}

/// Each primitive the table calls implemented or partial has a line: a case here or, since
/// phase 3c, a case of the quotation oracles (`tests/engine_quotations.rs`; `evalInsideQuot`
/// has its lines there, it needs the program's option and quotation depth). Since W10 (review
/// finding C12) also each `Native` row whose registry native is `Ported`
/// ([`oxilean_syntax::native::registry::ported`]): moving the comment primitives to `Native`
/// keeps their oracle lines required. A `Native` row may instead have its lines among the cases
/// of its family's native oracles (decision N5.2: `tests/fixtures/native/<family>/<step>/`,
/// every case replayed against real Lean's stored answer by `tests/native_<family>.rs`; the
/// merge of `interp`, 2026-12-08: `interpolatedStrNoAntiquot` is covered by the 948 cases of
/// `interp/AI1`); an implemented or partial primitive still needs a case of the engine's own
/// oracles.
#[test]
fn every_primitive_of_3a_has_lines() {
    let covered: BTreeSet<String> = CASES
        .iter()
        .chain(engine::quot::CASES)
        .flat_map(|c| c.prims.iter().map(|p| full(p)))
        .collect();
    let native_cases = native_case_names();
    let missing: Vec<&str> = PRIMITIVES
        .iter()
        .filter(|(name, status)| match status {
            PrimitiveStatus::Implemented { .. } | PrimitiveStatus::Partial { .. } => {
                !covered.contains(*name)
            }
            PrimitiveStatus::Native { .. } => {
                registry::ported(name) == Some(true)
                    && !covered.contains(*name)
                    && !native_cases.contains(*name)
            }
            PrimitiveStatus::NotImplemented { .. } | PrimitiveStatus::Omitted => false,
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(
        missing.is_empty(),
        "primitives without an oracle line: {missing:?}"
    );
}

/// The full names the cases of the native oracles can name: every identifier of the expression
/// column (the third) of each `cases.tsv` and `cases-port.tsv` below
/// `tests/fixtures/native/<family>/<step>/`, with Lean's candidates under `open Lean Parser`
/// (the identifier itself, `Lean.` and `Lean.Parser.` before it; the harness's `candidates`).
fn native_case_names() -> BTreeSet<String> {
    let root = common::fixtures_dir().join("native");
    let mut names = BTreeSet::new();
    let read = |dir: &std::path::Path| {
        std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .map(|entry| entry.unwrap_or_else(|e| panic!("{e}")).path())
            .filter(|p| p.is_dir())
            .collect::<Vec<_>>()
    };
    for family in read(&root) {
        for step in read(&family) {
            for file in ["cases.tsv", "cases-port.tsv"] {
                let path = step.join(file);
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                for expr in text.lines().filter_map(|l| l.split('\t').nth(2)) {
                    let words = expr.split(|c: char| {
                        !(c.is_alphanumeric() || matches!(c, '_' | '.' | '\'' | '«' | '»'))
                    });
                    for word in words.filter(|w| !w.is_empty()) {
                        names.insert(word.to_owned());
                        names.insert(format!("Lean.{word}"));
                        names.insert(format!("Lean.Parser.{word}"));
                    }
                }
            }
        }
    }
    names
}

#[test]
#[ignore]
fn program_writes() {
    let dir = common::required_var("OXILEAN_SYNTAX_OUT");
    let path = std::path::Path::new(&dir).join("engine_prims.lean");
    std::fs::write(&path, program()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    eprintln!("written: {}", path.display());
}

#[test]
fn oracle_regenerates() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    // Without backtraces Lean's panic lines are the same on every run.
    let output = std::process::Command::new(&lean)
        .arg("engine_prims.lean")
        .env("LEAN_BACKTRACE", "0")
        .current_dir(common::fixtures_dir().join("engine"))
        .output()
        .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
    let mut text = String::from_utf8(output.stdout).expect("Lean prints UTF-8");
    text.push_str(&String::from_utf8(output.stderr).expect("Lean prints UTF-8"));
    assert_eq!(output.status.code(), Some(0), "{text}");
    // The stored form: the `R` lines, then the other lines (panics and traces). Lean writes the
    // panics to standard error and the traces to standard output, or both interleaved on one
    // stream (seen with the guard script), so the `R` lines are compared in order and the
    // other lines as a multiset.
    let split = |t: &str| -> (Vec<String>, Vec<String>) {
        let (r, mut other): (Vec<String>, Vec<String>) = t
            .lines()
            .map(str::to_owned)
            .partition(|l| l.starts_with("R\t"));
        other.sort();
        (r, other)
    };
    assert!(
        split(&text) == split(ORACLE_OUT),
        "Lean's output differs from engine_prims.out"
    );
}
