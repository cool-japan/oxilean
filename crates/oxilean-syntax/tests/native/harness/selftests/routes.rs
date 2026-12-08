//! Tests of the Mathlib route (S0c2; decision N5.2 point 3; included by
//! `tests/native_harness.rs` only): where a family's answers are, the named skips with their
//! counts, and the regeneration's named skips. Every expected value is written in the test
//! before its first run.

use super::super::harness::authors::{antiquot_line, registry_row};
use super::super::harness::cases::{parse_cases, CASES_FILE};
use super::super::harness::lean::write_program;
use super::super::harness::oracle::{replay, summarize, token_table, SKIP_NO_GRAMMAR_ROOT};
use super::super::harness::steps::{
    answers_for, family_report, lean_variable, regenerate, regenerate_family, Answers, Regenerated,
    ENV_MATHLIB_LEAN, ENV_NATIVE_ORACLES, SKIP_NO_LEAN_BIN, SKIP_NO_MATHLIB_LEAN,
    SKIP_NO_NATIVE_ORACLES,
};
use oxilean_syntax::native::registry::FAMILIES;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "oxilean-native-routes-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{}: {e}", parent.display()));
    }
    std::fs::write(path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

/// A step directory `<root>/<family>/S1` with three cases over natives of the registry (no
/// `grammar=mathlib` flag), its branch list, its antiquotation list as the family's author
/// writes it (the registry's `AntiquotUse` rows of the family's natives: empty until a family
/// declares one; since the merge of `crossref` that family's `jsxText` row, `Jsx.lean:41`,
/// without which a `Ported` native's antiquotation is a failure of the report) and its program.
fn family_with_a_step(root: &Path, family: &str, native: &str) -> PathBuf {
    let dir = root.join(family);
    let step = dir.join("S1");
    let mut cases = String::new();
    for (id, input) in [("a", "x"), ("b", "y z"), ("c", "")] {
        cases.push_str(&format!("{id}\tL\t{native}\t\"{input}\"\t0\t-\tfalse\n"));
    }
    write(&step.join(CASES_FILE), &cases);
    write(&step.join("branches.tsv"), "L\tX.lean:1\tthe branch\n");
    let antiquots: String = FAMILIES
        .iter()
        .filter(|f| f.name == family)
        .flat_map(|f| f.natives.iter())
        .flat_map(|d| d.antiquots.iter().map(|u| registry_row(d.spec.name, u)))
        .map(|r| antiquot_line(&r) + "\n")
        .collect();
    write(&step.join("antiquots.tsv"), &antiquots);
    write_program(&step).unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// The names of the variables and the wording of the skips are the design's (N5.2 point 3).
#[test]
fn the_route_is_named_as_the_design_names_it() {
    assert_eq!(ENV_NATIVE_ORACLES, "OXILEAN_NATIVE_ORACLES");
    assert_eq!(ENV_MATHLIB_LEAN, "OXILEAN_MATHLIB_LEAN");
    assert_eq!(
        SKIP_NO_NATIVE_ORACLES,
        "skipped: OXILEAN_NATIVE_ORACLES is not set (Mathlib-native oracles are corpus side)"
    );
    assert_eq!(
        SKIP_NO_GRAMMAR_ROOT,
        "skipped: OXILEAN_GRAMMAR_ROOT is not set (case needs Mathlib's grammar layer)"
    );
    assert!(SKIP_NO_MATHLIB_LEAN.starts_with("skipped: OXILEAN_MATHLIB_LEAN is not set"));
    assert!(SKIP_NO_LEAN_BIN.starts_with("skipped: OXILEAN_LEAN_BIN is not set"));
    assert_eq!(lean_variable("comment"), "OXILEAN_LEAN_BIN");
    assert_eq!(lean_variable("verso"), "OXILEAN_LEAN_BIN");
    assert_eq!(lean_variable("crossref"), "OXILEAN_MATHLIB_LEAN");
    assert_eq!(lean_variable("script"), "OXILEAN_MATHLIB_LEAN");
}

/// Expected, written before the first run: a toolchain family's answers are beside its cases
/// whatever the variable says; a Mathlib family's are under the variable's root, or the named
/// skip without it.
#[test]
fn answers_are_beside_or_corpus_side() {
    let root = OsStr::new("corpus");
    for family in ["comment", "interp", "html", "verso", "verso_quot", "toml"] {
        assert_eq!(answers_for(family, None), Answers::Beside, "{family}");
        assert_eq!(answers_for(family, Some(root)), Answers::Beside, "{family}");
    }
    for family in ["crossref", "script"] {
        assert_eq!(
            answers_for(family, None),
            Answers::Skip(SKIP_NO_NATIVE_ORACLES.to_owned()),
            "{family}"
        );
        assert_eq!(
            answers_for(family, Some(root)),
            Answers::Under(PathBuf::from("corpus")),
            "{family}"
        );
    }
}

/// Expected, written before the first run: a Mathlib family without `OXILEAN_NATIVE_ORACLES`
/// has no failure, every one of its 3 cases counted under the named message and nothing else
/// counted; its labels are still checked (a label without a case is a failure even then).
#[test]
fn a_mathlib_family_without_its_answers_is_skipped_and_counted() {
    let root = temp_root("skip");
    let family = family_with_a_step(&root, "crossref", "Mathlib.CrossRef.stacksTagNoAntiquot");
    let report = family_report(&family, &answers_for("crossref", None));
    assert_eq!(report.failures(), Vec::<String>::new());
    let step = report.step("S1").unwrap_or_else(|| panic!("S1"));
    let skipped: BTreeMap<String, usize> = [(SKIP_NO_NATIVE_ORACLES.to_owned(), 3)].into();
    assert_eq!(step.summary.skipped, skipped);
    assert_eq!(
        (
            step.cases,
            step.summary.identical,
            step.summary.gaps.len(),
            step.summary.unported.len()
        ),
        (3, 0, 0, 0)
    );
    assert_eq!(step.stderr, None, "nothing was replayed");
    // Planted: a label without a case is reported although the answers are skipped.
    write(
        &family.join("S1").join("branches.tsv"),
        "L\tX.lean:1\tthe branch\nM\tX.lean:2\tno case\n",
    );
    let report = family_report(&family, &answers_for("crossref", None));
    assert_eq!(report.failures().len(), 1, "{:?}", report.failures());

    // With the variable but no file under it: a named failure, not a skip.
    let report = family_report(
        &family,
        &answers_for("crossref", Some(root.join("corpus").as_os_str())),
    );
    assert!(
        report
            .failures()
            .iter()
            .any(|f| f.contains("cases.out") && f.contains("crossref")),
        "{:?}",
        report.failures()
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Expected, written before the first run: `grammar=mathlib` cases without
/// `OXILEAN_GRAMMAR_ROOT` are counted under their named message, the other cases of the same
/// file are not (with the variable they are evaluated: the test says so and returns).
#[test]
fn grammar_mathlib_cases_are_skipped_and_counted() {
    if std::env::var_os(crate::grammar::ENV_GRAMMAR_ROOT).is_some() {
        eprintln!("skipped: {} is set", crate::grammar::ENV_GRAMMAR_ROOT);
        return;
    }
    let cases = parse_cases(
        "t",
        "m1\t\tMathlib.Tactic.superscript\t\"x\"\t0\tgrammar=mathlib\tfalse\n\
         m2\t\tMathlib.CrossRef.stacksTagParser\t\"x\"\t0\tgrammar=mathlib;quot=1\tfalse\n\
         n\t\tMathlib.CrossRef.stacksTagNoAntiquot\t\"x\"\t0\t-\tfalse\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let answers = super::super::harness::oracle::Answers::default();
    let results =
        replay(&cases, &answers, Some(&token_table(["x"]))).unwrap_or_else(|e| panic!("{e}"));
    let summary = summarize(&results);
    let skipped: BTreeMap<String, usize> = [(SKIP_NO_GRAMMAR_ROOT.to_owned(), 2)].into();
    assert_eq!(summary.skipped, skipped);
    // The third case runs. At step 0 the native was not ported and the run stopped at its named
    // gap; since the merge of `crossref` (step X1 ported `stacksTagNoAntiquot`, expected before
    // the run) the run ends without a gap and, with no answers given, meets the named outcome
    // that only a case that was run reaches: Lean has no line for it.
    assert!(summary.gaps.is_empty(), "{:?}", summary.gaps);
    assert_eq!(summary.broken, vec!["t:3: no Lean line for n".to_owned()]);
}

/// Expected, written before the first run: without the family's Lean variable nothing runs and
/// the result is the named skip of that variable; a Mathlib family without its answers is the
/// answers' skip; with a Lean that cannot be started the result is a difference, not a skip.
#[test]
fn regeneration_skips_are_named() {
    let root = temp_root("regen");
    let comment = family_with_a_step(&root, "comment", "Command.commentBody");
    let crossref = family_with_a_step(&root, "crossref", "Mathlib.CrossRef.stacksTagNoAntiquot");
    assert_eq!(
        regenerate_family(&comment, &Answers::Beside, None),
        Ok(vec![(
            "S1".to_owned(),
            Regenerated::Skipped(SKIP_NO_LEAN_BIN.to_owned())
        )])
    );
    let under = Answers::Under(root.join("corpus"));
    assert_eq!(
        regenerate_family(&crossref, &under, None),
        Ok(vec![(
            "S1".to_owned(),
            Regenerated::Skipped(SKIP_NO_MATHLIB_LEAN.to_owned())
        )])
    );
    let lean = OsStr::new("lean");
    assert_eq!(
        regenerate(
            "crossref",
            &crossref.join("S1"),
            &answers_for("crossref", None),
            Some(lean)
        ),
        Regenerated::Skipped(SKIP_NO_NATIVE_ORACLES.to_owned())
    );
    // No stored answers to compare with: a difference that names the file.
    let missing = regenerate("comment", &comment.join("S1"), &Answers::Beside, Some(lean));
    assert!(
        matches!(&missing, Regenerated::Differs(e) if e.contains("cases.out")),
        "{missing:?}"
    );
    // A Lean that cannot be started: a difference that names it.
    write(&comment.join("S1").join("cases.out"), "T\n");
    let no_lean = root.join("no-such-lean");
    let failed = regenerate(
        "comment",
        &comment.join("S1"),
        &Answers::Beside,
        Some(no_lean.as_os_str()),
    );
    assert!(
        matches!(&failed, Regenerated::Differs(e) if e.contains("no-such-lean")),
        "{failed:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
