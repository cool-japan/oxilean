//! **The replay test of the native family `interp`** (gates G-ORC and G-BR of the W10 native
//! design, decision N5.2 point 7; step I1). Copy of the pattern of `tests/native_comment.rs`
//! (read its header for what a family test pins).
//!
//! Fixtures: `tests/fixtures/native/interp/AI1/` (the oracle author's files, verbatim, hashes
//! in the progress log of the step) and `cases-port.tsv` (the porter's own cases, written for
//! every branch of the port that no author case reaches; real Lean's answers in
//! `cases-port.out`, the program in `cases-port.lean`).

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
const FAMILY: &str = "interp";

fn family_dir() -> PathBuf {
    common::fixtures_dir().join("native").join(FAMILY)
}

/// The cases of AI1 that end at the engine's category depth limit (a named gap, not a line of
/// real Lean, which has no nesting limit), written before the first replay from the author's
/// README ("For the porter") and the engine's limit (`DEFAULT_MAX_DEPTH` = 160 category levels,
/// `src/parser/state.rs`): 160 nested `s!` strings and 160 nested parentheses are 160 term levels
/// plus the outer one, each with its `-fn` twin; `is-n-8` and the `is-n-40*` cases are below it.
/// The name of the depth gap in the report (to be confirmed by the first run).
const DEPTH_GAP: &str = "depth limit";

const AI1_DEPTH_GAPS: &[&str] = &[
    "is-n-160",
    "is-n-160-fail-inside",
    "is-n-160-unterminated",
    "is-n-160-parens",
    "is-n-160-fn",
    "is-n-160-fail-inside-fn",
    "is-n-160-unterminated-fn",
    "is-n-160-parens-fn",
];

/// Gates G-ORC and G-BR (labels) for the family. Expected, written before the first run
/// (2026-12-08, progress log of step I1) from the author's files: step AI1 has 948 cases (lines
/// of `cases.tsv`) and 110 labels (111 lines of `branches.tsv` less the header), one exempt as
/// unreachable (`SG-no-newline-unreachable`, `Basic.lean:647-648`); the 8 cases of
/// [`AI1_DEPTH_GAPS`] stop at the depth gap of the engine, the other 940 give real Lean's line;
/// no case is skipped, none names a function without a port; real Lean printed no other line;
/// the family builds no antiquotation (empty `antiquots.tsv`, no `AntiquotUse`).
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
        ["AI1"]
    );
    let ai1 = report.step("AI1").unwrap_or_else(|| panic!("no step AI1"));
    eprintln!(
        "interp/AI1: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}",
        ai1.cases,
        ai1.summary.identical,
        ai1.summary.gaps,
        ai1.summary.skipped,
        ai1.summary.unported,
        ai1.labels.labels,
        ai1.labels.exempt,
        ai1.stderr
    );
    assert_eq!(ai1.cases, 948);
    let gaps: BTreeMap<String, (String, Option<String>)> = AI1_DEPTH_GAPS
        .iter()
        .map(|id| ((*id).to_owned(), (DEPTH_GAP.to_owned(), None)))
        .collect();
    assert_eq!(ai1.summary.gaps, gaps);
    assert_eq!(ai1.summary.identical, 948 - AI1_DEPTH_GAPS.len());
    assert_eq!(ai1.summary.skipped, BTreeMap::new());
    assert_eq!(ai1.summary.unported, BTreeMap::new());
    assert_eq!(ai1.labels.labels, 110);
    assert_eq!(ai1.labels.exempt, ["SG-no-newline-unreachable"]);
    assert_eq!(ai1.stderr, Some(Ok(0)));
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
                // The one line besides the `R` lines is the token table (`T`), which every
                // generated program prints (`tests/native/harness/lean.rs`, `IO.println ("T" ++
                // …)`; `native_comment` expects it too). The merge of `interp` corrected the 0
                // the track wrote without a run of real Lean.
                assert_eq!((step.as_str(), r_lines, other_lines), ("AI1", 948, 1));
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
        "oxilean-native-interp-plant-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let step = root.join(FAMILY).join("AI1");
    std::fs::create_dir_all(&step).unwrap_or_else(|e| panic!("{}: {e}", step.display()));
    let source = family_dir().join("AI1");
    for entry in std::fs::read_dir(&source).unwrap_or_else(|e| panic!("{e}")) {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        if let (true, Some(name)) = (path.is_file(), path.file_name()) {
            // Read and write (not `fs::copy`): the fixtures are read-only files, the copies must not be.
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(step.join(name), bytes).unwrap_or_else(|e| panic!("{e}"));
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
