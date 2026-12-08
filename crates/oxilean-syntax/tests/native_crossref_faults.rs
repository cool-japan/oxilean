//! **The planted faults of the native family `crossref`** (the W10 native design, decision
//! N2.6): each fault is an `EngineFault::Native { family: "crossref", fault }` id switched on
//! under the feature `instrument-faults`. The track of the family (T-xref) adds its G-ORC
//! faults here, each with the oracle cases it must break written before it is run.
//!
//! Step X1 (gate G-ORC, decision N7: "CrossRef: each `<x>Fn` accepts one more character") plants
//! six more, `<x>-one-more` (`oxilean_syntax::native::crossref`, constants `*_ONE_MORE`): after
//! its run the function consumes one more character, if the input has one. The cases each must
//! break are `tests/native/crossref/fault_expected.tsv`, written before the first fault run by
//! `handover/w10-x1-work/fault_expected.py` from the author's `cases.tsv` and real Lean's
//! `cases.out` alone: a direct case (the expression is the `NoAntiquot` constant) breaks iff the
//! run's end (the end position of the node's token, or the state's position when there is no
//! node) lies before the end of the text (before `end=` when given), because exactly then there
//! is a next character to take.
//!
//! Step S0c2 had planted here the unit-size check of the fault of gate **G-NOCHANGE** (N7, the
//! revision's L14), `stacks-tag-ported`: `Mathlib.CrossRef.stacksTagNoAntiquot`, then not ported,
//! behaving as if declared `Ported`. Step X1 ported the native, so the fault lost its host (X1
//! pinned that the switch had become inert); by the orchestrator's decision the merge of the
//! family (2026-12-08) removed the fault, its pass over the gold dump and that check (see
//! `oxilean_syntax::native::faults`); the per-merge gate G-BASE replaces the no-change pass.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::cases::{read_dir, NativeCase, OUT_FILE};
use harness::oracle::{parse_answers, replay, Outcome};
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::crossref::{
    DLMF_ID_ONE_MORE, JSX_TEXT_ALLOW_DOLLAR, LMFDB_ID_ONE_MORE, OEIS_ID_ONE_MORE,
    PIBASE_ID_ONE_MORE, STACKS_TAG_ONE_MORE, WIKIDATA_ID_ONE_MORE,
};
use oxilean_syntax::native::faults::CROSSREF;
use std::collections::BTreeSet;

/// The expected sets (`tests/native/crossref/fault_expected.tsv`: native, case id), written
/// before the first run.
fn expected(native: &str) -> BTreeSet<String> {
    let path = common::fixtures_dir()
        .parent()
        .map(|tests| {
            tests
                .join("native")
                .join("crossref")
                .join("fault_expected.tsv")
        })
        .unwrap_or_else(|| panic!("no tests directory"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(n, _)| *n == native)
        .map(|(_, id)| id.to_owned())
        .collect()
}

/// The ids of the direct cases of `native` (expression exactly its constant) whose line differs
/// from real Lean's, and the number of direct cases that are identical.
fn different(native: &str) -> (BTreeSet<String>, usize) {
    let dir = common::fixtures_dir()
        .join("native")
        .join("crossref")
        .join("AX1");
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    let direct: Vec<NativeCase> = cases.into_iter().filter(|c| c.expr == native).collect();
    let results = replay(&direct, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let mut broken = BTreeSet::new();
    let mut same = 0usize;
    for (case, outcome) in &results {
        match outcome {
            Outcome::Identical => same += 1,
            Outcome::Different(..) => {
                broken.insert(case.id.clone());
            }
            other => panic!("{}: {other:?}", case.id),
        }
    }
    (broken, same)
}

fn one_more_breaks(native: &str, fault: &'static str, direct_cases: usize) {
    let want = expected(native);
    assert!(!want.is_empty(), "the list of {native} is empty");
    assert_eq!(
        different(native),
        (BTreeSet::new(), direct_cases),
        "{native}: fault off"
    );
    let on = EngineFault::Native {
        family: CROSSREF,
        fault,
    };
    let (broken, same) = with_fault(on, || different(native));
    eprintln!(
        "{native}/{fault}: {} cases differ, {same} identical",
        broken.len()
    );
    assert_eq!(broken.len() + same, direct_cases);
    assert_eq!(
        broken.difference(&want).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{native}: broken but not expected"
    );
    assert_eq!(
        want.difference(&broken).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{native}: expected but not broken"
    );
}

/// The direct cases of each native (counted from `cases.tsv`: the lines whose expression is the
/// constant) and the number of expected breaks (counted from the data by the script).
#[test]
fn stacks_tag_one_more() {
    one_more_breaks(
        "Mathlib.CrossRef.stacksTagNoAntiquot",
        STACKS_TAG_ONE_MORE,
        636,
    );
}

#[test]
fn wikidata_id_one_more() {
    one_more_breaks(
        "Mathlib.CrossRef.wikidataIdNoAntiquot",
        WIKIDATA_ID_ONE_MORE,
        677,
    );
}

#[test]
fn lmfdb_id_one_more() {
    one_more_breaks("Mathlib.CrossRef.lmfdbIdNoAntiquot", LMFDB_ID_ONE_MORE, 637);
}

#[test]
fn pibase_id_one_more() {
    one_more_breaks(
        "Mathlib.CrossRef.pibaseIdNoAntiquot",
        PIBASE_ID_ONE_MORE,
        759,
    );
}

#[test]
fn dlmf_id_one_more() {
    one_more_breaks("Mathlib.CrossRef.dlmfIdNoAntiquot", DLMF_ID_ONE_MORE, 679);
}

#[test]
fn oeis_id_one_more() {
    one_more_breaks("Mathlib.CrossRef.oeisIdNoAntiquot", OEIS_ID_ONE_MORE, 689);
}

/// The AX2 cases the fault test replays: all but the depth-limit cases (gaps, not lines), and the
/// cases with `grammar=mathlib` only when `OXILEAN_GRAMMAR_ROOT` is set.
fn ax2_in_scope(c: &NativeCase) -> bool {
    !c.id.starts_with("aqt-deep-")
        && (!c.ctx.mathlib || std::env::var_os("OXILEAN_GRAMMAR_ROOT").is_some())
}

/// The ids of AX2's cases whose line differs from real Lean's, with the fault `fault` on, and the
/// number that are identical. AX2's answers are corpus side (Mathlib family): `None` without
/// `OXILEAN_NATIVE_ORACLES`.
fn ax2_different(fault: Option<&'static str>) -> Option<(BTreeSet<String>, usize)> {
    let root = std::env::var_os(harness::steps::ENV_NATIVE_ORACLES)?;
    let dir = common::fixtures_dir()
        .join("native")
        .join("crossref")
        .join("AX2");
    let text = std::fs::read_to_string(
        std::path::PathBuf::from(root)
            .join("crossref")
            .join("AX2")
            .join(OUT_FILE),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    let cases: Vec<NativeCase> = read_dir(&dir)
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        // the depth-limit cases are gaps, not lines (`tests/native_crossref.rs`); the fault does
        // not change that
        .filter(ax2_in_scope)
        .collect();
    let run = || replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let results = match fault {
        Some(fault) => with_fault(
            EngineFault::Native {
                family: CROSSREF,
                fault,
            },
            run,
        ),
        None => run(),
    };
    let mut broken = BTreeSet::new();
    let mut same = 0usize;
    for (case, outcome) in &results {
        match outcome {
            Outcome::Identical => same += 1,
            Outcome::Different(..) => {
                broken.insert(case.id.clone());
            }
            other => panic!("{}: {other:?}", case.id),
        }
    }
    Some((broken, same))
}

/// Gate G-ORC, planted fault of `jsxText` (decision N7 names none beyond "one per native"):
/// `jsx-text-allow-dollar` removes `$` from `jsxTextForbidden` (`Jsx.lean:38`). The cases it must
/// break (`fault_expected.tsv`, rows of `ProofWidgets.Jsx.jsxText`) were written before the first
/// run by `handover/w10-x2-work/fault_expected.py` from AX2's `cases.tsv` and real Lean's
/// `cases.out` alone: 441 of the 900 cases (a text run that ends at a `$` before the end, and an
/// antiquotation position where the text function now succeeds with a longer run; a tie in
/// `orelseFnCore`'s `takeLongest` keeps the antiquotation, `Basic.lean:249-252`). The cases that
/// need Mathlib's term parser (`grammar=mathlib`) are replayed only with `OXILEAN_GRAMMAR_ROOT`, and
/// the expected rows are filtered the same way. Needs `OXILEAN_NATIVE_ORACLES`; with both
/// variables 882 cases (900 less the 18 `aqt-deep-*` ones) are compared, 437 of the 441 expected rows among them.
#[test]
fn jsx_text_allow_dollar() {
    let native = "ProofWidgets.Jsx.jsxText";
    let dir = common::fixtures_dir()
        .join("native")
        .join("crossref")
        .join("AX2");
    let all = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let in_scope: BTreeSet<String> = all
        .iter()
        .filter(|c| ax2_in_scope(c))
        .map(|c| c.id.clone())
        .collect();
    let want: BTreeSet<String> = expected(native).intersection(&in_scope).cloned().collect();
    assert!(!want.is_empty());
    let Some(off) = ax2_different(None) else {
        eprintln!("{}", harness::steps::SKIP_NO_NATIVE_ORACLES);
        return;
    };
    assert_eq!(off, (BTreeSet::new(), in_scope.len()), "fault off");
    let Some((broken, same)) = ax2_different(Some(JSX_TEXT_ALLOW_DOLLAR)) else {
        return;
    };
    eprintln!(
        "{native}/{JSX_TEXT_ALLOW_DOLLAR}: {} cases differ, {same} identical",
        broken.len()
    );
    assert_eq!(broken.len() + same, in_scope.len());
    assert_eq!(
        broken.difference(&want).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "broken but not expected"
    );
    assert_eq!(
        want.difference(&broken).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "expected but not broken"
    );
}
