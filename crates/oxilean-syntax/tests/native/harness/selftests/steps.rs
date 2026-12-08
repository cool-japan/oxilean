//! Tests of the step layout, the label check and the antiquotation check (S0c1b entries 1-3;
//! included by `tests/native_harness.rs` only). Every expected value is written in the test
//! before its first run; each planted fault turns its check red.

use super::super::harness::authors::{
    antiquot_line, check_antiquots, check_antiquots_of, check_labels, parse_antiquots,
    parse_branches, registry_row, AntiquotRow,
};
use super::super::harness::cases::{parse_cases, CASES_FILE, OUT_FILE};
use super::super::harness::lean::write_program;
use super::super::harness::steps::{family_report, step_dirs, Answers};
use oxilean_syntax::grammar::{CompileError, NativeOrigin, NativeSpec};
use oxilean_syntax::native::registry::{
    AntiquotBehavior, AntiquotUse, Family, FnArgs, InfoArgs, NativeDef, NativeFunc, FAMILIES,
};
use oxilean_syntax::parser::{ParserFn, ParserInfo};
use std::path::{Path, PathBuf};

fn temp_root(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("oxilean-native-steps-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{}: {e}", parent.display()));
    }
    std::fs::write(path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

/// The self-check's `R` lines of `ids` and its `T` line: a `cases.out` real Lean wrote for those
/// cases (the self-check program runs each case independently).
fn answers_for(ids: &[&str]) -> String {
    let text = std::fs::read_to_string(super::super::selfcheck_dir().join(OUT_FILE))
        .unwrap_or_else(|e| panic!("{e}"));
    let mut out = String::new();
    for line in text.lines() {
        let id = line.split('\t').nth(1).unwrap_or_default();
        if line.starts_with("T\t") || (line.starts_with("R\t") && ids.contains(&id)) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The self-check's case lines of `ids` (the cases `answers_for` has the answers of).
fn cases_for(ids: &[&str], covers: &str) -> String {
    let text = std::fs::read_to_string(super::super::selfcheck_dir().join(CASES_FILE))
        .unwrap_or_else(|e| panic!("{e}"));
    let mut out = String::new();
    for line in text.lines().skip(1) {
        let mut fields: Vec<&str> = line.split('\t').collect();
        if ids.contains(&fields[0]) {
            fields[1] = covers;
            out.push_str(&fields.join("\t"));
            out.push('\n');
        }
    }
    assert_eq!(
        out.lines().count(),
        ids.len(),
        "every id is a self-check case"
    );
    out
}

/// A family directory `comment/` with two author steps (`A0`: two cases, `B1`: one case and a
/// porter's case), programs generated, answers beside.
fn two_steps(root: &Path) -> PathBuf {
    let family = root.join("comment");
    let a0 = family.join("A0");
    write(
        &a0.join(CASES_FILE),
        &cases_for(&["x-full-ident", "x-crlf"], "L1"),
    );
    write(
        &a0.join("branches.tsv"),
        "L1\tLean/Parser/Term.lean:1\tone branch\n\
         L2-unreachable\tLean/Parser/Term.lean:2\tUNREACHABLE: no input reaches it\n",
    );
    write(&a0.join("antiquots.tsv"), "");
    write(
        &a0.join(OUT_FILE),
        &answers_for(&["x-full-ident", "x-crlf"]),
    );
    let b1 = family.join("B1");
    write(&b1.join(CASES_FILE), &cases_for(&["x-end-mid"], "M1"));
    write(
        &b1.join("cases-port.tsv"),
        &cases_for(&["x-start-end"], "M1"),
    );
    write(
        &b1.join("branches.tsv"),
        "label\tlean\twhat\nM1\tX.lean:1\tm\n",
    );
    write(&b1.join("antiquots.tsv"), "# none\n");
    write(
        &b1.join(OUT_FILE),
        &answers_for(&["x-end-mid", "x-start-end"]),
    );
    for dir in [&a0, &b1] {
        write_program(dir).unwrap_or_else(|e| panic!("{e}"));
    }
    family
}

/// Expected (written before the first run): A0 2 cases identical, 1 exempt label; B1 2 cases
/// identical; no failure; the antiquotation check of `comment` agrees (both sides empty).
#[test]
fn a_family_of_two_steps_replays() {
    let root = temp_root("two");
    let family = two_steps(&root);
    assert_eq!(
        step_dirs(&family)
            .unwrap_or_else(|e| panic!("{e}"))
            .iter()
            .map(|d| d
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_owned())
            .collect::<Vec<_>>(),
        vec!["A0", "B1"]
    );
    let report = family_report(&family, &Answers::Beside);
    assert_eq!(report.failures(), Vec::<String>::new());
    let a0 = report.step("A0").unwrap_or_else(|| panic!("A0"));
    assert_eq!((a0.cases, a0.summary.identical), (2, 2));
    assert_eq!(a0.labels.exempt, vec!["L2-unreachable"]);
    let b1 = report.step("B1").unwrap_or_else(|| panic!("B1"));
    assert_eq!((b1.cases, b1.summary.identical), (2, 2));
    assert_eq!(b1.stderr, Some(Ok(0)));
    assert!(report.antiquots.errors.is_empty() && report.antiquots.agreed.is_empty());

    // Answers under a root `<root>/<family>/<step>/` (Mathlib families).
    let under = root.join("answers");
    for step in ["A0", "B1"] {
        let from = family.join(step).join(OUT_FILE);
        let text = std::fs::read_to_string(&from).unwrap_or_else(|e| panic!("{e}"));
        write(&under.join("comment").join(step).join(OUT_FILE), &text);
        std::fs::remove_file(&from).unwrap_or_else(|e| panic!("{e}"));
    }
    let report = family_report(&family, &Answers::Under(under));
    assert_eq!(report.failures(), Vec::<String>::new());
    assert_eq!(
        report
            .steps
            .iter()
            .map(|s| s.summary.identical)
            .sum::<usize>(),
        4
    );
    // Answers beside but missing: a named failure per step.
    assert_eq!(family_report(&family, &Answers::Beside).failures().len(), 2);
    // Skipped with the caller's reason: counted, labels still checked.
    let report = family_report(&family, &Answers::Skip("skipped: test".to_owned()));
    assert_eq!(report.failures(), Vec::<String>::new());
    assert_eq!(
        report
            .steps
            .iter()
            .map(|s| s.summary.skipped.get("skipped: test").copied().unwrap_or(0))
            .sum::<usize>(),
        4
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Planted (expected before the first run): a stale program of one step, a changed answer, a
/// case file directly in the family directory, a family directory not named after a family —
/// each is a failure of the report.
#[test]
fn planted_step_layout_faults_are_caught() {
    let root = temp_root("faults");
    let family = two_steps(&root);
    let program = family.join("B1").join("cases.lean");
    let text = std::fs::read_to_string(&program).unwrap_or_else(|e| panic!("{e}"));
    write(&program, &text.replacen("(some 3)", "(some 2)", 1));
    let failures = family_report(&family, &Answers::Beside).failures();
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].starts_with("comment/B1: "), "{failures:?}");
    write(&program, &text);

    let out = family.join("A0").join(OUT_FILE);
    let answers = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("{e}"));
    write(&out, &answers.replacen("\tok\t", "\terror\t", 1));
    let failures = family_report(&family, &Answers::Beside).failures();
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("different"), "{failures:?}");
    write(&out, &answers);
    assert!(family_report(&family, &Answers::Beside)
        .failures()
        .is_empty());

    write(&family.join(CASES_FILE), "");
    assert!(step_dirs(&family).is_err());
    assert_eq!(family_report(&family, &Answers::Beside).failures().len(), 1);
    let not_a_family = root.join("vquot");
    std::fs::create_dir_all(&not_a_family).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        family_report(&not_a_family, &Answers::Beside)
            .failures()
            .len(),
        1
    );
    let _ = std::fs::remove_dir_all(&root);
}

fn cases(text: &str) -> Vec<super::super::harness::cases::NativeCase> {
    parse_cases("t", text).unwrap_or_else(|e| panic!("{e}"))
}

const BRANCHES: &str = "A\tX.lean:1\ta\nB\tX.lean:2\tb\n\
                        C-unreachable\tX.lean:3\tUNREACHABLE (the arm after a total match)\n";

/// The label check, and its four planted faults (expected before the first run): a label
/// without a case; a case naming an unknown label; an exempt label with a case; the suffix
/// without the `UNREACHABLE` reason (and the reason without the suffix, and a reason mark with
/// no reason text).
#[test]
fn the_label_check_and_its_planted_faults() {
    let branches = parse_branches("b", BRANCHES).unwrap_or_else(|e| panic!("{e}"));
    let ok = cases("c1\tA\tident\t\"x\"\t0\t-\tfalse\nc2\tA,B\tident\t\"x\"\t0\t-\tfalse\n");
    let report = check_labels(&branches, &ok);
    assert_eq!(report.errors, Vec::<String>::new());
    assert_eq!((report.labels, report.exempt.len()), (3, 1));

    // 1. A label without a case.
    let r = check_labels(&branches, &cases("c1\tA\tident\t\"x\"\t0\t-\tfalse\n"));
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    assert!(r.errors[0].contains("label B") && r.errors[0].contains("has no case"));
    // 2. A case naming an unknown label.
    let mut bad = ok.clone();
    bad[0].covers.push("Z".to_owned());
    let r = check_labels(&branches, &bad);
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    assert!(r.errors[0].contains("names the label Z"));
    // 3. An exempt label with a case.
    let mut bad = ok.clone();
    bad[1].covers.push("C-unreachable".to_owned());
    let r = check_labels(&branches, &bad);
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    assert!(r.errors[0].contains("marked unreachable"));
    // 4. The suffix without the reason; the reason without the suffix; an empty reason.
    for (text, what) in [
        (
            "A\tX:1\ta\nB\tX:2\tb\nC-unreachable\tX:3\tno input reaches it\n",
            "suffix only",
        ),
        (
            "A\tX:1\ta\nB\tX:2\tb\nC\tX:3\tUNREACHABLE: total match\n",
            "reason only",
        ),
        (
            "A\tX:1\ta\nB\tX:2\tb\nC-unreachable\tX:3\tUNREACHABLE: \n",
            "empty reason",
        ),
    ] {
        let b = parse_branches("b", text).unwrap_or_else(|e| panic!("{e}"));
        let r = check_labels(&b, &ok);
        assert_eq!(r.errors.len(), 1, "{what}: {:?}", r.errors);
        assert!(r.exempt.is_empty(), "{what}");
    }
    // A label written twice; a line of two fields.
    let twice =
        parse_branches("b", "A\tX:1\ta\nA\tX:2\tb\nB\tX:3\tb\n").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check_labels(&twice, &ok).errors.len(), 1);
    assert!(parse_branches("b", "A\tX:1\n").is_err());
}

fn info_none(_: &dyn InfoArgs) -> Result<ParserInfo, CompileError> {
    Ok(ParserInfo::default())
}

fn builder_none(_: &FnArgs<'_>) -> Result<ParserFn, CompileError> {
    Err(CompileError::UnknownNative("test".to_owned()))
}

const USE: AntiquotUse = AntiquotUse {
    name: "x",
    kind: "X.x",
    anonymous: true,
    is_pseudo_kind: false,
    behavior: AntiquotBehavior::AcceptLhs,
    in_info: true,
    lean: "X.lean:7 (applied :9)",
};

static TEST_NATIVES: &[NativeDef] = &[
    NativeDef {
        spec: NativeSpec {
            name: "T.ported",
            origin: NativeOrigin::Opaque,
            params: &[],
        },
        lean: "X.lean:1",
        info: info_none,
        func: NativeFunc::Ported(builder_none),
        antiquots: &[USE],
    },
    NativeDef {
        spec: NativeSpec {
            name: "T.bare",
            origin: NativeOrigin::Opaque,
            params: &[],
        },
        lean: "X.lean:2",
        info: info_none,
        func: NativeFunc::Ported(builder_none),
        antiquots: &[],
    },
    NativeDef {
        spec: NativeSpec {
            name: "T.later",
            origin: NativeOrigin::Opaque,
            params: &[],
        },
        lean: "X.lean:3",
        info: info_none,
        func: NativeFunc::NotPorted,
        antiquots: &[],
    },
];

static TEST_FAMILY: Family = Family {
    name: "test",
    natives: TEST_NATIVES,
    fn_maps: &[],
    helpers: &[],
};

fn row(native: &str) -> AntiquotRow {
    registry_row(native, &USE)
}

/// The antiquotation check (expected before the first run): the registry's rows read back
/// through the file format agree; planted faults in both directions are failures for a
/// `Ported` native and named pending entries for a `NotPorted` one; a field changed is a
/// failure; a native outside the family is a failure.
#[test]
fn the_antiquotation_check_and_its_planted_faults() {
    // The registry's own rows, written and read back, agree with every family of the registry.
    let mut empty_errors = Vec::new();
    for fam in FAMILIES {
        let rows: Vec<AntiquotRow> = fam
            .natives
            .iter()
            .flat_map(|d| d.antiquots.iter().map(|u| registry_row(d.spec.name, u)))
            .collect();
        let text: String = rows.iter().map(|r| antiquot_line(r) + "\n").collect();
        let back = parse_antiquots("a", &text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, rows);
        let report = check_antiquots(fam.name, &back);
        assert_eq!(report.errors, Vec::<String>::new(), "{}", fam.name);
        assert!(report.pending.is_empty(), "{}", fam.name);
        // An empty file: a failure for every native not `NotPorted` that declares an
        // antiquotation, pending for the others (until the merge of `html` no family had such
        // a native: the check was "no error").
        let empty = check_antiquots(fam.name, &[]);
        let want: Vec<String> = fam
            .natives
            .iter()
            .filter(|d| !matches!(d.func, NativeFunc::NotPorted) && !d.antiquots.is_empty())
            .map(|d| format!("{}: registry lists, author has none", d.spec.name))
            .collect();
        assert_eq!(empty.errors, want, "{}", fam.name);
        empty_errors.extend(empty.errors);
    }
    // Pinned (the merge of `html`, written before the run): the one such native is
    // `contentWith` (`Lean/Data/Html/Syntax.lean:510`, `mkAntiquot "content" contentKind`).
    // The merge of `crossref` (written before the run) adds `jsxText`, ported by step X2, whose
    // body applies `mkAntiquot "jsxText" `ProofWidgets.Jsx.jsxText`
    // (`ProofWidgets/Data/Html/Jsx.lean:41`); in the registry's family order (`crossref` before
    // `html`). The merge of `script` (written before the run) adds `scriptParser`, ported by
    // step P1, whose body applies `mkAntiquot antiquotName `term (isPseudoKind := true)`
    // (`Mathlib/Util/Superscript.lean:191`); the family `script` comes between `crossref` and
    // `html`. The merge of `verso_quot` (written before the run) adds, after `html` in the
    // registry's family order, the 28 natives of steps Q1 and Q2 whose functions apply
    // `mkAntiquot` (`VERSO_QUOT_ANTIQUOT_NATIVES`, in the family's declaration order):
    // `inlineCode` (`nodeWithAntiquot "code"`, `Lean/DocString/Syntax.lean:629`),
    // `metadataContentsLit` (`:514`), `inline` and `block` (`:645`, `:791`) and the 24
    // `{ fn := xQuot }` natives (`nodeWithAntiquot`, `:649-848`).
    assert_eq!(
        empty_errors,
        vec![
            "ProofWidgets.Jsx.jsxText: registry lists, author has none".to_owned(),
            "Mathlib.Tactic.Superscript.scriptParser: registry lists, author has none".to_owned(),
            "Lean.Html.Syntax.contentWith: registry lists, author has none".to_owned(),
        ]
        .into_iter()
        .chain(
            VERSO_QUOT_ANTIQUOT_NATIVES
                .iter()
                .map(|n| format!("{n}: registry lists, author has none"))
        )
        .collect::<Vec<String>>()
    );
    assert_eq!(row("T.ported").lean, "X.lean:7");
    assert_eq!(row("T.ported").behavior, "acceptLhs");

    let good = check_antiquots_of(&TEST_FAMILY, &[row("T.ported"), row("T.ported")]);
    assert_eq!(
        (good.agreed.clone(), good.errors.len()),
        (vec!["T.ported".to_owned()], 0)
    );
    // Registry lists, author has none (Ported): failure.
    let r = check_antiquots_of(&TEST_FAMILY, &[]);
    assert_eq!(r.errors, vec!["T.ported: registry lists, author has none"]);
    // Author lists, registry has none: failure when Ported, pending when NotPorted.
    let r = check_antiquots_of(
        &TEST_FAMILY,
        &[row("T.ported"), row("T.bare"), row("T.later")],
    );
    assert_eq!(r.errors, vec!["T.bare: author lists, registry has none"]);
    assert_eq!(r.pending, vec!["T.later: author lists, registry has none"]);
    // A field changed (each field once).
    for change in [
        |r: &mut AntiquotRow| r.name = "y".to_owned(),
        |r: &mut AntiquotRow| r.kind = "X.y".to_owned(),
        |r: &mut AntiquotRow| r.anonymous = false,
        |r: &mut AntiquotRow| r.is_pseudo_kind = true,
        |r: &mut AntiquotRow| r.behavior = "default".to_owned(),
        |r: &mut AntiquotRow| r.in_info = false,
        |r: &mut AntiquotRow| r.lean = "X.lean:8".to_owned(),
    ] {
        let mut bad = row("T.ported");
        change(&mut bad);
        let r = check_antiquots_of(&TEST_FAMILY, &[bad]);
        assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
        assert!(r.errors[0].contains("differ"));
    }
    // A native outside the family.
    let r = check_antiquots_of(&TEST_FAMILY, &[row("T.ported"), row("U.other")]);
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    // The file format: header and comments; bad Booleans and behaviours.
    let text = format!(
        "native\tname\tkind\ta\tp\tb\ti\tl\n# c\n{}\n",
        antiquot_line(&row("T.ported"))
    );
    assert_eq!(parse_antiquots("a", &text), Ok(vec![row("T.ported")]));
    for bad in [
        "T\tx\tK\tyes\tfalse\tdefault\ttrue\tX:1",
        "T\tx\tK\ttrue\tfalse\tDefault\ttrue\tX:1",
        "T\tx\tK\ttrue\tfalse\tdefault\ttrue",
    ] {
        assert!(parse_antiquots("a", bad).is_err(), "{bad}");
    }
}

/// The registry's `jsxText` constant as an author would write it agrees (both sides list it;
/// the comparison is field by field, whether the native is `NotPorted`, as at step 0, or
/// `Ported`, as since the merge of `crossref`).
#[test]
fn an_author_row_of_a_not_ported_native_is_compared_when_the_registry_has_it() {
    let line = "ProofWidgets.Jsx.jsxText\tjsxText\tProofWidgets.Jsx.jsxText\ttrue\tfalse\tdefault\ttrue\tProofWidgets/Data/Html/Jsx.lean:41\n";
    let rows = parse_antiquots("a", line).unwrap_or_else(|e| panic!("{e}"));
    let r = check_antiquots("crossref", &rows);
    assert_eq!(r.errors, Vec::<String>::new());
    assert_eq!(r.agreed, vec!["ProofWidgets.Jsx.jsxText"]);
    let r = check_antiquots(
        "crossref",
        &parse_antiquots(
            "a",
            &line.replace(
                "\ttrue\tfalse\tdefault\ttrue",
                "\ttrue\ttrue\tdefault\ttrue",
            ),
        )
        .unwrap_or_else(|e| panic!("{e}")),
    );
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
}

/// The natives of the family `verso_quot` with an `AntiquotUse`, in its declaration order
/// (`src/native/verso_quot/mod.rs`).
const VERSO_QUOT_ANTIQUOT_NATIVES: [&str; 28] = [
    "Lean.Doc.Parser.Block.blockquote",
    "Lean.Doc.Parser.Block.codeblock",
    "Lean.Doc.Parser.Block.command",
    "Lean.Doc.Parser.Block.directive",
    "Lean.Doc.Parser.Block.dl",
    "Lean.Doc.Parser.Block.footnote_ref",
    "Lean.Doc.Parser.Block.header",
    "Lean.Doc.Parser.Block.link_ref",
    "Lean.Doc.Parser.Block.metadata_block",
    "Lean.Doc.Parser.Block.ol",
    "Lean.Doc.Parser.Block.para",
    "Lean.Doc.Parser.Block.ul",
    "Lean.Doc.Parser.DescItem.item",
    "Lean.Doc.Parser.Inline.bold",
    "Lean.Doc.Parser.Inline.display_math",
    "Lean.Doc.Parser.Inline.emph",
    "Lean.Doc.Parser.Inline.footnote",
    "Lean.Doc.Parser.Inline.image",
    "Lean.Doc.Parser.Inline.inline_math",
    "Lean.Doc.Parser.Inline.linebreak",
    "Lean.Doc.Parser.Inline.link",
    "Lean.Doc.Parser.Inline.role",
    "Lean.Doc.Parser.Inline.text",
    "Lean.Doc.Parser.ListItem.item",
    "Lean.Doc.Parser.block",
    "Lean.Doc.Parser.inline",
    "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.inlineCode",
    "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.metadataContentsLit",
];
