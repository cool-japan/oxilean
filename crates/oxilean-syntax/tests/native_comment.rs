//! **The replay test of the native family `comment`** (gates G-ORC and G-BR of the W10 native
//! design, decision N5.2 point 7; step S0c2). It is the worked example every track copies as
//! `tests/native_<family>.rs`: the harness does the work
//! (`tests/native/harness/`, entry point [`harness::steps::family_report`]), the family test
//! pins the numbers.
//!
//! The fixtures are `tests/fixtures/native/comment/<author step>/`: the oracle author's
//! `cases.tsv`, `branches.tsv`, `antiquots.tsv` verbatim (never edited: the merge compares them
//! byte for byte with the author's directory and the orchestrator's hashes), the generated
//! `cases.lean` (`native_program_writes` of `tests/native_harness.rs`), real Lean's output
//! `cases.out` (standard output, then standard error; `LEAN_BACKTRACE=0`) and the porter's own
//! `cases-port.tsv`.
//!
//! **What a family test must pin**, each number written down before the first run and from a
//! source that is not the code under test (Lean's sources, the author's files):
//!
//! 1. the report has no failure ([`harness::steps::FamilyReport::failures`]: an unreadable
//!    file, a stored program that is not the generator's output, a label without a case or a
//!    case with an unknown label, a different or broken case, other output lines that differ,
//!    an antiquotation row that disagrees with the registry);
//! 2. per author step: the number of cases; the cases that stop at a named gap, **by id**, with
//!    the native and the part (a native of another family that is not ported, a pending part of
//!    a `Partial` native); the identical cases (all the others); the skipped cases by reason
//!    (none for a toolchain family; for a Mathlib family the two named messages of the
//!    harness); the cases whose function has no port (`unported`: **empty** once the step's
//!    functions are ported: every function a case names is a native, a constant of the grammar
//!    data or a declared helper of the registry); the labels exempt as unreachable, by name;
//! 3. the antiquotation check: which natives agree with the author's rows, and no pending one
//!    once the family is ported;
//! 4. `answers_regenerate`: real Lean on the stored programs gives the stored answers (skipped
//!    with its named message without the family's Lean variable).
//!
//! A Mathlib family (`crossref`, `script`) is written the same way: [`answers_of`] gives the
//! corpus-side answers (`OXILEAN_NATIVE_ORACLES`) or the named skip, and the test pins the
//! skip count for the run without the variable beside the counts for the run with it.
//!
//! The family's planted fault (gate G-ORC) is `tests/native_comment_faults.rs`.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::steps::{answers_of, family_report, lean_variable, regenerate_family, Regenerated};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The family.
const FAMILY: &str = "comment";

fn family_dir() -> PathBuf {
    common::fixtures_dir().join("native").join(FAMILY)
}

/// The cases of A0 that reach the Verso body (`docComment` with `doc.verso` true, `moduleDoc`
/// with `doc.verso.module` true or, when that is not set, `doc.verso` true, each after an opener
/// that succeeds; `Term.lean:214-218`, `Command.lean:60-61`, `DocString/Parser.lean:2250-2282`).
/// Until the merge of the native family `verso` (2026-12-08) these 12 stopped at the named gap
/// of `Lean.Parser.Command.versoCommentBody`; with the native ported each gives real Lean's line
/// (measured at that merge: 555 of 555 identical, no gap).
const A0_VERSO_CASES: &[&str] = &[
    "cm-w-doc-verso-opt-true",
    "cm-w-doc-verso-opt-true-plain-text",
    "cm-w-doc-verso-opt-true-unterminated",
    "cm-w-doc-verso-opener-cut",
    "cm-w-plain-verso-true-then-doc",
    "cm-w-mod-verso-doc-true",
    "cm-w-mod-verso-module-true",
    "cm-w-mod-verso-module-true-doc-false",
    "cm-wvs-cache-no-outer-hit",
    "cm-wvs-cache-outer-hit-control",
    "cm-wvs-cache-outer-hit-plain-doc",
    "cm-wvs-cache-restored",
];

/// Gates G-ORC and G-BR (labels) for the family. Expected, written before the first run
/// (2026-12-08, progress log of S0c2): step A0 has 555 cases (the author's count); 12 stopped at
/// the gap of the Verso body until the merge of the family `verso`, since then every case
/// ([`A0_VERSO_CASES`] among them) gives real Lean's line; no
/// case is skipped, none names a function without a port; 91 labels, one exempt as unreachable
/// (`DCO-nonatom-unreachable`, `Term.lean:50`); real Lean printed no other line; the family
/// builds no antiquotation (the author's `antiquots.tsv` is empty and so is the registry's
/// `AntiquotUse` set of the family: nothing agreed, nothing pending).
#[test]
fn replay_agrees() {
    let report = family_report(&family_dir(), &answers_of(FAMILY));
    let failures = report.failures();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        report
            .steps
            .iter()
            .map(|s| s.step.as_str())
            .collect::<Vec<_>>(),
        ["A0"]
    );
    let a0 = report.step("A0").unwrap_or_else(|| panic!("no step A0"));
    eprintln!(
        "comment/A0: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        a0.cases,
        a0.summary.identical,
        a0.gap_counts(),
        a0.summary.skipped,
        a0.summary.unported,
        a0.labels.labels,
        a0.labels.exempt,
        a0.stderr
    );
    assert_eq!(a0.cases, 555);
    assert_eq!(a0.summary.gaps, BTreeMap::new());
    assert_eq!(a0.summary.identical, 555);
    assert_eq!(A0_VERSO_CASES.len(), 12);
    assert_eq!(a0.summary.skipped, BTreeMap::new());
    assert_eq!(a0.summary.unported, BTreeMap::new());
    assert_eq!(a0.labels.labels, 91);
    assert_eq!(a0.labels.exempt, ["DCO-nonatom-unreachable"]);
    assert_eq!(a0.stderr, Some(Ok(0)));
    assert_eq!(
        (&report.antiquots.agreed, &report.antiquots.pending),
        (&Vec::new(), &Vec::new())
    );
    let declared: Vec<&str> = oxilean_syntax::native::registry::natives()
        .filter(|(family, def)| *family == FAMILY && !def.antiquots.is_empty())
        .map(|(_, def)| def.spec.name)
        .collect();
    assert_eq!(declared, Vec::<&str>::new(), "AntiquotUse of the family");
}

/// Real Lean on the stored programs gives the stored answers (`OXILEAN_LEAN_BIN`, one Lean
/// process per step directory: run with `--test-threads=1`); skipped with the named message
/// without the variable.
#[test]
fn answers_regenerate() {
    let lean = std::env::var_os(lean_variable(FAMILY));
    let results = regenerate_family(&family_dir(), &answers_of(FAMILY), lean.as_deref())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(results.len(), 1, "the step directories");
    for (step, result) in results {
        match result {
            Regenerated::Skipped(reason) => eprintln!("{FAMILY}/{step}: {reason}"),
            Regenerated::Same {
                r_lines,
                other_lines,
            } => {
                eprintln!("{FAMILY}/{step}: regenerated, {r_lines} R lines, {other_lines} others");
                assert_eq!((step.as_str(), r_lines, other_lines), ("A0", 555, 1));
            }
            Regenerated::Differs(e) => panic!("{FAMILY}/{step}: {e}"),
        }
    }
}

/// The two gates seen red on the family's own files (planted in a copy below the temporary
/// directory; the fixtures are not touched). Expected, written before the first run: one answer
/// of real Lean changed (the position of the first `R` line one byte further) is one failure
/// that names that case (G-ORC); one label added to `branches.tsv` that no case covers is one
/// failure that names the label (G-BR); the untouched copy has none.
#[test]
fn planted_changes_are_caught() {
    let root = std::env::temp_dir().join(format!(
        "oxilean-native-comment-plant-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let step = root.join(FAMILY).join("A0");
    std::fs::create_dir_all(&step).unwrap_or_else(|e| panic!("{}: {e}", step.display()));
    let source = family_dir().join("A0");
    for entry in std::fs::read_dir(&source).unwrap_or_else(|e| panic!("{e}")) {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        if let (true, Some(name)) = (path.is_file(), path.file_name()) {
            std::fs::copy(&path, step.join(name)).unwrap_or_else(|e| panic!("{e}"));
        }
    }
    let failures = || family_report(&root.join(FAMILY), &answers_of(FAMILY)).failures();
    assert_eq!(failures(), Vec::<String>::new(), "the untouched copy");

    // G-ORC: one answer changed.
    let out = step.join("cases.out");
    let stored = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("{e}"));
    let line = stored
        .lines()
        .find(|l| l.starts_with("R\t"))
        .unwrap_or_else(|| panic!("no R line"));
    let mut cells: Vec<String> = line.split('\t').map(str::to_owned).collect();
    let id = cells[1].clone();
    let pos: usize = cells[3].parse().unwrap_or_else(|e| panic!("{line}: {e}"));
    cells[3] = (pos + 1).to_string();
    std::fs::write(&out, stored.replacen(line, &cells.join("\t"), 1))
        .unwrap_or_else(|e| panic!("{e}"));
    let caught = failures();
    assert_eq!(caught.len(), 1, "{caught:?}");
    assert!(caught[0].contains(&id), "{caught:?}");
    std::fs::write(&out, &stored).unwrap_or_else(|e| panic!("{e}"));

    // G-BR: a label no case covers.
    let branches = step.join("branches.tsv");
    let mut labels = std::fs::read_to_string(&branches).unwrap_or_else(|e| panic!("{e}"));
    labels.push_str("ZZ-planted\tTerm.lean:1\ta branch without a case\n");
    std::fs::write(&branches, labels).unwrap_or_else(|e| panic!("{e}"));
    let caught = failures();
    assert_eq!(caught.len(), 1, "{caught:?}");
    assert!(caught[0].contains("ZZ-planted"), "{caught:?}");
    let _ = std::fs::remove_dir_all(&root);
}
