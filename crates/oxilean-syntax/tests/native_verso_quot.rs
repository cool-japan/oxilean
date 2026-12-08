//! **The replay test of the native family `verso_quot`** (the Verso quotation grammar; gates
//! G-ORC, G-BR and G-AQ of the W10 native design, decision N5.2 point 7; step Q1). Written after
//! `tests/native_comment.rs`: the harness does the work (`tests/native/harness/`), this test
//! pins the numbers.
//!
//! The fixtures are `tests/fixtures/native/verso_quot/<author step>/`: the oracle author's
//! `cases.tsv`, `branches.tsv`, `antiquots.tsv` verbatim (never edited), the generated
//! `cases.lean` and real Lean's output `cases.out` (standard output, then standard error;
//! `LEAN_BACKTRACE=0`).
//!
//! The family's planted faults (gate G-ORC) are `tests/native_verso_quot_faults.rs`.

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
const FAMILY: &str = "verso_quot";

fn family_dir() -> PathBuf {
    common::fixtures_dir().join("native").join(FAMILY)
}

/// The cases of AQ1 (the author's count, `README.md` of AQ1).
const AQ1_CASES: usize = 3223;

/// The 5 cases of AQ1 whose expression writes the escape `\r` (`aq1-x-ao-cr-in-string`,
/// `-lf-input`, `aq1-x-ao-crlf-string-crlf-input`, `aq1-x-cr-cr-run`, `-then-ws`) differed in
/// step Q1 because the shared case reader read `\r` as the letter `r` (stop condition
/// S-SHARED). The merge of the family `html` gave the reader Lean's escape (U+000D,
/// `Lean/Parser/Basic.lean` `quotedCharCoreFn`); since the merge of `verso_quot` they are
/// ordinary cases that must be identical (no allowance any more).
/// The cases of AQ1 that stop at the engine's depth limit (the named gap `depth limit`,
/// `EngineGap::DepthLimit`: 160 nested category parsers, `DEFAULT_MAX_DEPTH`, decision (a) of
/// `crate::engine`; not a part of this family). **Amended after the second run** (2026-12-08):
/// the first run stopped at the failures before it reached the gap assertion. Each nests 160 or
/// more terms inside `metadataContentsLit`'s field values.
const AQ1_DEPTH_GAPS: &[&str] = &[
    "aq1-mc-deep-list-160",
    "aq1-mc-deep-parens-1000",
    "aq1-mc-deep-parens-160",
    "aq1-mc-deep-parens-160-unclosed",
];

/// The labels of AQ1's `branches.tsv` (the author's count; none exempt as unreachable).
const AQ1_LABELS: usize = 234;

/// The cases of AQ2 (the author's count, `README.md` of AQ2).
const AQ2_CASES: usize = 5868;

/// The labels of AQ2's `branches.tsv` (the author's count; none exempt as unreachable).
const AQ2_LABELS: usize = 345;

/// The cases of AQ2 that stop at the depth limit (the named gap `depth limit`,
/// `EngineGap::DepthLimit`, 160 levels shared by the category guard and the native guard of
/// `inlineQuot`/`blockQuot`, decision N3.5; Lean has no limit and parses every one of them, the
/// author's README). **Predicted before the first run** (2026-12-08 13:05, progress log of
/// w10-q2) from the case ids and the README: the `nest-*-160/161/320` families, the two
/// `-160-bad` ones and the nested lists `long-ul-dash-1500`, `long-ol-1500`, `long-ul-dash-300`,
/// `long-ul-empty-400`, `long-dl-500` (55). **Measured** by the probe on a 2 MiB thread
/// ([`aq2_deep_cases_end_on_a_2mib_thread`]): these 52; the prediction was off in three ids:
/// `nest-dir-160` and `nest-link-160-bad` give Lean's line (a directive level and the bad link
/// stay under the limit), `nest-mixed-block-80` stops (each of its 80 levels is a block and an
/// inline level).
const AQ2_DEPTH_GAPS: &[&str] = &[
    "aq2-long-dl-500",
    "aq2-long-ol-1500",
    "aq2-long-ul-dash-1500",
    "aq2-long-ul-dash-300",
    "aq2-long-ul-empty-400",
    "aq2-nest-block-bq-160",
    "aq2-nest-block-bq-161",
    "aq2-nest-block-bq-320",
    "aq2-nest-block-dir-160",
    "aq2-nest-block-dir-161",
    "aq2-nest-block-dir-320",
    "aq2-nest-block-dl-160",
    "aq2-nest-block-dl-161",
    "aq2-nest-block-dl-320",
    "aq2-nest-block-para-160",
    "aq2-nest-block-para-161",
    "aq2-nest-block-para-320",
    "aq2-nest-block-ul-160",
    "aq2-nest-block-ul-161",
    "aq2-nest-block-ul-320",
    "aq2-nest-bold-160",
    "aq2-nest-bold-161",
    "aq2-nest-bold-320",
    "aq2-nest-bq-160",
    "aq2-nest-bq-160-bad",
    "aq2-nest-bq-161",
    "aq2-nest-bq-320",
    "aq2-nest-dir-161",
    "aq2-nest-dir-320",
    "aq2-nest-dl-160",
    "aq2-nest-dl-161",
    "aq2-nest-dl-320",
    "aq2-nest-emph-160",
    "aq2-nest-emph-161",
    "aq2-nest-emph-320",
    "aq2-nest-inline-emph-160",
    "aq2-nest-inline-emph-161",
    "aq2-nest-inline-emph-320",
    "aq2-nest-link-161",
    "aq2-nest-link-320",
    "aq2-nest-mixed-block-80",
    "aq2-nest-ol-160",
    "aq2-nest-ol-161",
    "aq2-nest-ol-320",
    "aq2-nest-para-emph-160",
    "aq2-nest-para-emph-161",
    "aq2-nest-para-emph-320",
    "aq2-nest-role-161",
    "aq2-nest-role-320",
    "aq2-nest-ul-160",
    "aq2-nest-ul-161",
    "aq2-nest-ul-320",
];

/// The natives of the family with an `AntiquotUse` (28): the two rows of AQ1's `antiquots.tsv`
/// and the 26 rows of AQ2's (`inline`, `block` and the 24 `nodeWithAntiquot` uses of the Quot
/// functions, the orchestrator's decision for step Q2).
const DECLARED_ANTIQUOTS: &[&str] = &[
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

/// Gates G-ORC, G-BR (labels) and G-AQ for the family. Expected, written before the first run
/// (2026-12-08, progress log of w10-q1) from the author's files and Lean's sources: step AQ1 has
/// 3223 cases; every one gives real Lean's line (amended: but [`AQ1_DEPTH_GAPS`]) (no case reaches a native of step Q2: the
/// author's README says lines 634-640 are reached by none); none is skipped; none names a
/// function without a port; 234 labels, none exempt; real Lean printed no other line; the two
/// rows of `antiquots.tsv` agree with the registry (`inlineCode`, `metadataContentsLit`); pending
/// are the uses of `inline` and `block` (step Q2, `NotPorted`, no row of AQ1).
///
/// **Amended after the first run** (2026-12-08): 5 cases differed for a reason outside the family
/// (the shared reader's `\r`, stop condition S-SHARED) and were allowed to differ; **at the
/// merge** (written before the run): the reader has Lean's escape, so AQ1 is 3,219 identical and
/// the 4 depth gaps, nothing different.
#[test]
fn replay_agrees() {
    let report = family_report(&family_dir(), &answers_of(FAMILY));
    let failures = report.failures();
    let shown: Vec<&String> = failures.iter().take(60).collect();
    assert!(
        failures.is_empty(),
        "{} failures, first: {shown:#?}",
        failures.len()
    );
    assert_eq!(
        report
            .steps
            .iter()
            .map(|s| s.step.as_str())
            .collect::<Vec<_>>(),
        ["AQ1", "AQ2"]
    );
    let aq1 = report.step("AQ1").unwrap_or_else(|| panic!("no step AQ1"));
    let aq2 = report.step("AQ2").unwrap_or_else(|| panic!("no step AQ2"));
    for step in [aq1, aq2] {
        eprintln!(
            "verso_quot/{}: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} \
             labels, exempt {:?}, other lines {:?}",
            step.step,
            step.cases,
            step.summary.identical,
            step.gap_counts(),
            step.summary.skipped,
            step.summary.unported,
            step.labels.labels,
            step.labels.exempt,
            step.stderr,
        );
    }
    eprintln!(
        "verso_quot: antiquots agreed {:?} pending {:?}",
        report.antiquots.agreed, report.antiquots.pending
    );
    assert_eq!(aq1.cases, AQ1_CASES);
    let gaps: BTreeMap<String, (String, Option<String>)> = AQ1_DEPTH_GAPS
        .iter()
        .map(|id| ((*id).to_owned(), ("depth limit".to_owned(), None)))
        .collect();
    assert_eq!(aq1.summary.gaps, gaps);
    assert_eq!(aq1.summary.identical, AQ1_CASES - AQ1_DEPTH_GAPS.len());
    assert_eq!(aq1.summary.skipped, BTreeMap::new());
    assert_eq!(aq1.summary.unported, BTreeMap::new());
    assert_eq!(aq1.labels.labels, AQ1_LABELS);
    assert_eq!(aq1.labels.exempt, Vec::<String>::new());
    assert_eq!(aq1.stderr, Some(Ok(0)));
    assert_eq!(aq2.cases, AQ2_CASES);
    let gaps: BTreeMap<String, (String, Option<String>)> = AQ2_DEPTH_GAPS
        .iter()
        .map(|id| ((*id).to_owned(), ("depth limit".to_owned(), None)))
        .collect();
    assert_eq!(aq2.summary.gaps, gaps);
    assert_eq!(aq2.summary.identical, AQ2_CASES - AQ2_DEPTH_GAPS.len());
    assert_eq!(aq2.summary.skipped, BTreeMap::new());
    assert_eq!(aq2.summary.unported, BTreeMap::new());
    assert_eq!(aq2.labels.labels, AQ2_LABELS);
    assert_eq!(aq2.labels.exempt, Vec::<String>::new());
    assert_eq!(aq2.stderr, Some(Ok(0)));
    let mut agreed = report.antiquots.agreed.clone();
    agreed.sort();
    assert_eq!(
        agreed, DECLARED_ANTIQUOTS,
        "every declared use equals its author row"
    );
    assert_eq!(report.antiquots.pending, Vec::<String>::new());
    let mut declared: Vec<&str> = oxilean_syntax::native::registry::natives()
        .filter(|(family, def)| *family == FAMILY && !def.antiquots.is_empty())
        .map(|(_, def)| def.spec.name)
        .collect();
    declared.sort();
    assert_eq!(declared, DECLARED_ANTIQUOTS, "AntiquotUse of the family");
}

/// Every native of the family is declared `Ported`: the 8 of step Q1 and the 26 of step Q2.
#[test]
fn every_native_of_the_family_is_ported() {
    let natives: Vec<&str> = oxilean_syntax::native::registry::natives()
        .filter(|(family, _)| *family == FAMILY)
        .map(|(_, def)| def.spec.name)
        .collect();
    assert_eq!(natives.len(), 34, "the family's natives (decision N2.4)");
    for name in natives {
        assert_eq!(
            oxilean_syntax::native::registry::ported(name),
            Some(true),
            "{name}"
        );
    }
}

/// Real Lean on the stored programs gives the stored answers (`OXILEAN_LEAN_BIN`, one Lean
/// process per step directory: run with `--test-threads=1`); skipped with the named message
/// without the variable.
#[test]
fn answers_regenerate() {
    let lean = std::env::var_os(lean_variable(FAMILY));
    let results = regenerate_family(&family_dir(), &answers_of(FAMILY), lean.as_deref())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(results.len(), 2, "the step directories");
    for (step, result) in results {
        match result {
            Regenerated::Skipped(reason) => eprintln!("{FAMILY}/{step}: {reason}"),
            Regenerated::Same {
                r_lines,
                other_lines,
            } => {
                eprintln!("{FAMILY}/{step}: regenerated, {r_lines} R lines, {other_lines} others");
                let expected = if step == "AQ1" { AQ1_CASES } else { AQ2_CASES };
                assert_eq!(r_lines, expected, "{step}");
            }
            Regenerated::Differs(e) => panic!("{FAMILY}/{step}: {e}"),
        }
    }
}

/// **Probe (step Q2)**: the AQ2 cases with the deepest nesting and the longest inputs, replayed on
/// a thread with a 2 MiB stack (the default of a test thread): every one must end with a line or
/// a named gap, never with a stack overflow (decision N3.5). Prints each outcome.
#[test]
fn aq2_deep_cases_end_on_a_2mib_thread() {
    let handle = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let dir = family_dir().join("AQ2");
            let cases = harness::cases::read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
            let text = std::fs::read_to_string(dir.join(harness::cases::OUT_FILE))
                .unwrap_or_else(|e| panic!("{e}"));
            let answers = harness::oracle::parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
            let deep: Vec<_> = cases
                .into_iter()
                .filter(|c| c.id.contains("-nest-") || c.id.contains("-long-"))
                .collect();
            let mut lines = Vec::new();
            for case in &deep {
                let start = std::time::Instant::now();
                let one = harness::oracle::replay(std::slice::from_ref(case), &answers, None)
                    .unwrap_or_else(|e| panic!("{e}"));
                let line = format!(
                    "{} {:?} {:?}",
                    case.id,
                    start.elapsed(),
                    one.first().map(|(_, o)| o)
                );
                eprintln!("{}", line.chars().take(300).collect::<String>());
                lines.push(line);
            }
            lines
        })
        .unwrap_or_else(|e| panic!("{e}"));
    let lines = handle
        .join()
        .unwrap_or_else(|_| panic!("the probe thread panicked"));
    assert!(!lines.is_empty());
}

/// The toolchain engine (for the depth measurement).
fn engine() -> &'static oxilean_syntax::engine::core_env::CoreEngine {
    static ENGINE: std::sync::OnceLock<oxilean_syntax::engine::core_env::CoreEngine> =
        std::sync::OnceLock::new();
    ENGINE.get_or_init(|| {
        oxilean_syntax::engine::core_env::core_engine()
            .unwrap_or_else(|e| panic!("the shipped grammar builds: {e}"))
    })
}

/// Runs the function `f` on `input` with the depth limit `max_depth`, recording the depth marks.
fn run_native(
    f: &oxilean_syntax::parser::ParserFn,
    input: &str,
    max_depth: usize,
) -> oxilean_syntax::parser::ParserState {
    use oxilean_syntax::parser::{run_parser_fn, InputContext, ParserModuleContext, ParserState};
    let e = engine();
    let mut s = ParserState::new(input, oxilean_syntax::syntax::BytePos::new(0));
    s.max_depth = max_depth;
    s.depth_marks = Some(Vec::new());
    run_parser_fn(
        f,
        InputContext::new(input, "<input>"),
        ParserModuleContext::new(std::sync::Arc::new(e.env.clone())),
        e.env.state.token_table(),
        &mut s,
    );
    s
}

/// A shape of nesting of the Quot natives: its name, whether it goes through `block` (else
/// `inline`), and the input of `n` nested levels (the forms of AQ2's `nest-*` cases).
type QuotShape = (&'static str, bool, fn(usize) -> String);

fn quot_shapes() -> Vec<QuotShape> {
    vec![
        ("emph-in-link", false, |n| {
            format!("{}$x{}", "_ [".repeat(n), "]($u) _".repeat(n))
        }),
        ("link", false, |n| {
            format!("{}$x{}", "[".repeat(n), "]($u)".repeat(n))
        }),
        ("role", false, |n| {
            format!("{}$x{}", "{n}[".repeat(n), "]".repeat(n))
        }),
        ("blockquote", true, |n| {
            format!("{}$b:block", "> ".repeat(n))
        }),
        ("ul", true, |n| format!("{}$b:block", "* ".repeat(n))),
        ("dl", true, |n| ": $x ".repeat(n)),
        ("mixed", true, |n| format!("{}$b:block", "> * ".repeat(n))),
    ]
}

/// Bytes per level: the lowest address recorded at each depth, first to last depth, divided by
/// the levels between them (as `tests/engine_depth.rs`).
fn per_level(marks: &[(usize, usize)]) -> (usize, usize) {
    let mut lowest: BTreeMap<usize, usize> = BTreeMap::new();
    for &(depth, addr) in marks {
        let e = lowest.entry(depth).or_insert(addr);
        *e = (*e).min(addr);
    }
    let (Some((&d0, &a0)), Some((&d1, &a1))) = (lowest.iter().next(), lowest.iter().next_back())
    else {
        return (0, 0);
    };
    if d1 <= d0 {
        return (0, d1);
    }
    (a0.abs_diff(a1) / (d1 - d0), d1)
}

/// The most stack one level of the recursion `inlineQuot` / `blockQuot` used over the shapes of
/// [`quot_shapes`] in a debug build (step Q2, 2026-12-08: `role`, `{n}[…]`), pinned as an upper
/// bound: 160 levels of it are 1,370,560 bytes, 65 % of a 2 MiB stack, a margin of 726,592 bytes.
/// A release build uses less.
const MAX_BYTES_PER_QUOT_LEVEL: usize = 8_566;

/// **Decision N3.5 for the recursive natives `inlineQuot`/`blockQuot`, as amended at the merge
/// of the family** (the orchestrator's decision, 2026-12-08): `DEFAULT_MAX_DEPTH` counted levels
/// of the deepest native recursion stay **inside** a 2 MiB stack in a debug build, with the
/// measured margin written down ([`MAX_BYTES_PER_QUOT_LEVEL`]); no weight per native level and no
/// lower limit for native levels (either would stop where Lean does not, at a depth the engine
/// reads today). The stack one native level uses is measured with the depth marks on a 256 MiB
/// thread over the shapes of [`quot_shapes`] (100 levels, no limit): the costliest is at most the
/// pinned bound and 160 of it fit a 2 MiB stack; then twice the default depth of every shape on
/// a 2 MiB thread ends with the named gap `DepthLimit`, not a crash.
#[test]
fn quot_recursion_stays_inside_a_2mib_stack() {
    use oxilean_syntax::native::verso_quot::{block_quot, inline_quot};
    use oxilean_syntax::parser::{EngineGap, DEFAULT_MAX_DEPTH};
    let measured = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let inline = inline_quot::inline().unwrap_or_else(|e| panic!("{e}"));
            let block = block_quot::block().unwrap_or_else(|e| panic!("{e}"));
            quot_shapes()
                .into_iter()
                .map(|(name, is_block, make)| {
                    let f = if is_block { &block } else { &inline };
                    let s = run_native(f, &make(100), 100_000);
                    let (bytes, depth) = per_level(s.depth_marks.as_deref().unwrap_or(&[]));
                    (name, bytes, depth, s.has_error(), s.gap.is_some())
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the measuring thread panicked"));
    let mut worst = 0;
    for (name, bytes, depth, error, gap) in &measured {
        eprintln!(
            "verso_quot depth: {name}: {bytes} bytes per level over {depth} levels (error {error}, gap {gap})"
        );
        assert!(!gap, "{name}: no gap without a limit");
        assert!(*depth >= 100, "{name}: {depth} levels recorded");
        worst = worst.max(*bytes);
    }
    eprintln!(
        "verso_quot depth: worst {worst} bytes per level, x {DEFAULT_MAX_DEPTH} = {} bytes of {} (margin {})",
        worst * DEFAULT_MAX_DEPTH,
        2usize << 20,
        (2usize << 20).saturating_sub(worst * DEFAULT_MAX_DEPTH)
    );
    assert!(
        worst <= MAX_BYTES_PER_QUOT_LEVEL,
        "{worst} bytes per level exceed the pinned bound {MAX_BYTES_PER_QUOT_LEVEL}"
    );
    assert!(
        worst * DEFAULT_MAX_DEPTH < 2 << 20,
        "{worst} bytes per level x {DEFAULT_MAX_DEPTH} exceeds 2 MiB"
    );
    let gaps = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let inline = inline_quot::inline().unwrap_or_else(|e| panic!("{e}"));
            let block = block_quot::block().unwrap_or_else(|e| panic!("{e}"));
            quot_shapes()
                .into_iter()
                .map(|(name, is_block, make)| {
                    let f = if is_block { &block } else { &inline };
                    let s = run_native(f, &make(2 * DEFAULT_MAX_DEPTH), DEFAULT_MAX_DEPTH);
                    (name, s.gap)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the 2 MiB thread panicked"));
    for (name, gap) in gaps {
        assert!(
            matches!(gap, Some(EngineGap::DepthLimit(_))),
            "{name}: {gap:?}"
        );
    }
}
