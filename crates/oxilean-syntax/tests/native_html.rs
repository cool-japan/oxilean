//! **The replay test of the native family `html`** (gates G-ORC and G-BR of the W10 native
//! design, decision N5.2 point 7; step H1), written after `tests/native_comment.rs`.
//!
//! The fixtures are `tests/fixtures/native/html/AH1/`: the oracle author's `cases.tsv`,
//! `branches.tsv`, `antiquots.tsv`, the generated `cases.lean` and real Lean's `cases.out`,
//! verbatim (never edited; the merge compares them with the author's directory and the
//! orchestrator's hashes).

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::steps::{answers_of, family_report, lean_variable, regenerate_family, Regenerated};
use oxilean_syntax::engine::core_env::{core_engine, CoreEngine};
use oxilean_syntax::native::html::parsers::content_fn;
use oxilean_syntax::parser::{
    run_parser_fn, EngineGap, InputContext, ParserModuleContext, ParserState, DEFAULT_MAX_DEPTH,
};
use oxilean_syntax::syntax::BytePos;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// The family.
const FAMILY: &str = "html";

fn family_dir() -> PathBuf {
    common::fixtures_dir().join("native").join(FAMILY)
}

/// The cases of `AH1` that stop at the engine's named depth gap (`DepthLimit`, the native
/// guard of `contentItemFn`'s element arm at `DEFAULT_MAX_DEPTH` = 160 levels; Lean has no
/// limit), written before the first replay (progress log of w10-h1): every case that nests
/// elements deeper than 160 (`deep-161` … `deep-1000`, the 320-deep variants, `mixed-names`
/// with 320 names) and `deep-term-100` (each `html%` level inside an interpolation adds term
/// category levels to the shared counter; `deep-term-40` stays within it).
const DEPTH_GAPS: &[&str] = &[
    "h-content-deep-1000",
    "h-content-deep-161",
    "h-content-deep-200",
    "h-content-deep-320",
    "h-content-deep-320-attrs",
    "h-content-deep-320-comment",
    "h-content-deep-320-interp",
    "h-content-deep-320-mismatch",
    "h-content-deep-320-selfclose",
    "h-content-deep-320-unclosed",
    "h-content-deep-321",
    "h-content-deep-500",
    "h-content-deep-mixed-names",
    "h-content-deep-term-100",
    "h-content-q1-deep-320",
    "h-elem-deep-320",
    "h-item-deep-320",
];

/// Gates G-ORC and G-BR (labels) for the family. Expected, written before the first run
/// (2026-12-08, progress log of w10-h1): 1163 cases (the author's count), 133 labels and none
/// exempt (the author's README: no label unreachable), real Lean printed no other line, the
/// author's one antiquotation row (`contentWith`) agrees with the registry; the cases at the
/// depth gap are [`DEPTH_GAPS`]; every other case gives real Lean's line. No case differs.
///
/// **Amended at the merge of the track** (w10-m-html, 2026-12-08), to the orchestrator's
/// expectation written before the merge (not a measured value): step H1 counted 155 cases the
/// shared harness could not run (S-SHARED), 128 `rawSymbol` cases that leave Lean's default
/// arguments out (`Html/Syntax.lean:149`) and 27 `contentWith` cases whose `ParserFn` argument
/// the specification refused; with the merge's shared edits (the harness fills the defaults of
/// the toolchain's signature dump, `ParamKind::ParserFn`, the escape `\r` of the case
/// language) they run: 1,146 identical, 17 at the depth gap, none broken.
#[test]
fn replay_agrees() {
    let report = family_report(&family_dir(), &answers_of(FAMILY));
    let a = report.step("AH1").unwrap_or_else(|| panic!("no step AH1"));
    eprintln!(
        "html/AH1: {} cases, {} identical, gaps {:?}, skipped {:?}, unported {:?}, {} labels, \
         exempt {:?}, other lines {:?}, antiquots agreed {:?} pending {:?}",
        a.cases,
        a.summary.identical,
        a.gap_counts(),
        a.summary.skipped,
        a.summary.unported,
        a.labels.labels,
        a.labels.exempt,
        a.stderr,
        report.antiquots.agreed,
        report.antiquots.pending,
    );
    assert_eq!(a.cases, 1163);
    let gaps: BTreeMap<String, (String, Option<String>)> = DEPTH_GAPS
        .iter()
        .map(|id| ((*id).to_owned(), ("depth limit".to_owned(), None)))
        .collect();
    assert_eq!(a.summary.gaps, gaps);
    assert_eq!(a.summary.different, Vec::<String>::new());
    assert_eq!(a.summary.broken, Vec::<String>::new());
    assert_eq!(a.summary.identical, 1163 - DEPTH_GAPS.len());
    assert_eq!(a.summary.skipped, BTreeMap::new());
    assert_eq!(a.summary.unported, BTreeMap::new());
    assert_eq!(a.labels.labels, 133);
    assert_eq!(a.labels.exempt, Vec::<String>::new());
    assert_eq!(a.labels.errors, Vec::<String>::new());
    assert_eq!(a.stderr, Some(Ok(0)));
    assert_eq!(a.program, None, "the stored program is the generator's");
    assert_eq!(a.errors, Vec::<String>::new());
    assert_eq!(
        (&report.antiquots.agreed, &report.antiquots.pending),
        (
            &vec!["Lean.Html.Syntax.contentWith".to_owned()],
            &Vec::new()
        )
    );
    assert_eq!(report.antiquots.errors, Vec::<String>::new());
    let unported: Vec<&str> = oxilean_syntax::native::registry::natives()
        .filter(|(family, def)| {
            *family == FAMILY
                && !matches!(
                    def.func,
                    oxilean_syntax::native::registry::NativeFunc::Ported(_)
                )
        })
        .map(|(_, def)| def.spec.name)
        .collect();
    assert_eq!(
        unported,
        Vec::<&str>::new(),
        "every native of the family is ported"
    );
}

/// The end of the first string literal of `text` (the byte after its closing quote), Lean's
/// escapes skipped.
fn literal_end(text: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    let (_, '"') = chars.next()? else {
        return None;
    };
    while let Some((i, ch)) = chars.next() {
        match ch {
            '\\' => {
                chars.next()?;
            }
            '"' => return Some(i + 1),
            _ => {}
        }
    }
    None
}

/// The 128 `rawSymbol` cases that leave Lean's default arguments out, run with them written out
/// (`trailingWs := false`, `expected := [s!"'{sym}'"]`, `Html/Syntax.lean:149`) in a copy of
/// `AH1` below the temporary directory, against real Lean's stored answers for the same ids: a
/// check of the defaults the harness fills from the signature dump against the defaults read
/// from Lean's source. Expected, written before the first run (step H1): all 128 identical;
/// what is left is the stored program (it no longer is the generator's output for the rewritten
/// expressions). Amended after H1's first run: one case differed, `h-raw-cr-sym` (the case
/// language read the escape `\r` of `rawSymbol "\r"` as `r`), and the 27 `contentWith` cases
/// were refused (their `ParserFn` argument). **Amended at the merge** (w10-m-html, 2026-12-08,
/// before the run): both shared edits are made, so every case outside the depth gap is
/// identical.
#[test]
fn raw_symbol_with_defaults_written_out() {
    let root = std::env::temp_dir().join(format!(
        "oxilean-native-html-defaults-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let step = root.join(FAMILY).join("AH1");
    std::fs::create_dir_all(&step).unwrap_or_else(|e| panic!("{}: {e}", step.display()));
    let source = family_dir().join("AH1");
    for name in ["branches.tsv", "antiquots.tsv", "cases.lean", "cases.out"] {
        std::fs::copy(source.join(name), step.join(name)).unwrap_or_else(|e| panic!("{e}"));
    }
    let cases = std::fs::read_to_string(source.join("cases.tsv")).unwrap_or_else(|e| panic!("{e}"));
    let head = "Lean.Html.Syntax.rawSymbol ";
    let mut rewritten = 0usize;
    let mut out = String::new();
    for line in cases.lines() {
        let mut cells: Vec<String> = line.split('\t').map(str::to_owned).collect();
        if let Some(rest) = cells
            .get(2)
            .and_then(|e| e.strip_prefix(head))
            .map(str::to_owned)
        {
            let end = literal_end(&rest).unwrap_or_else(|| panic!("{line}"));
            let (lit, args) = rest.split_at(end);
            let args: Vec<&str> = args.split_whitespace().collect();
            let expected = format!("[\"'{}'\"]", &lit[1..lit.len() - 1]);
            let filled = match args.as_slice() {
                [] => Some(format!("{head}{lit} false {expected}")),
                [ws] => Some(format!("{head}{lit} {ws} {expected}")),
                _ => None,
            };
            if let Some(expr) = filled {
                cells[2] = expr;
                rewritten += 1;
            }
        }
        out.push_str(&cells.join("\t"));
        out.push('\n');
    }
    std::fs::write(step.join("cases.tsv"), out).unwrap_or_else(|e| panic!("{e}"));
    let report = family_report(&root.join(FAMILY), &answers_of(FAMILY));
    let a = report.step("AH1").unwrap_or_else(|| panic!("no step AH1"));
    eprintln!(
        "html/AH1 with defaults: {rewritten} rewritten, {} identical, {} different, {} broken",
        a.summary.identical,
        a.summary.different.len(),
        a.summary.broken.len()
    );
    assert_eq!(rewritten, 128);
    assert_eq!(a.summary.different, Vec::<String>::new());
    assert_eq!(a.summary.broken, Vec::<String>::new());
    assert_eq!(a.summary.identical, 1163 - DEPTH_GAPS.len());
    assert!(
        a.program.is_some(),
        "the stored program is not the rewritten cases'"
    );
    let _ = std::fs::remove_dir_all(&root);
}

fn engine() -> &'static CoreEngine {
    static ENGINE: OnceLock<CoreEngine> = OnceLock::new();
    ENGINE.get_or_init(|| core_engine().unwrap_or_else(|e| panic!("the shipped grammar: {e}")))
}

/// `content` (`contentWith contentItemFn`) on `input` with the depth limit `max_depth`,
/// recording the depth marks.
fn run_content(input: &str, max_depth: usize) -> ParserState {
    let f = content_fn().unwrap_or_else(|e| panic!("{e}"));
    let e = engine();
    let mut s = ParserState::new(input, BytePos::new(0));
    s.max_depth = max_depth;
    s.depth_marks = Some(Vec::new());
    run_parser_fn(
        &f,
        InputContext::new(input, "<input>"),
        ParserModuleContext::new(Arc::new(e.env.clone())),
        e.env.state.token_table(),
        &mut s,
    );
    s
}

fn nested(n: usize) -> String {
    format!("{}x{}", "<a>".repeat(n), "</a>".repeat(n))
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

/// G-DEPTH (unit), the stack one native level of `contentItemFn` → `element` → `contentWith`
/// costs (decision N3.5), measured with the depth marks on a 256 MiB thread over shapes of
/// nesting (plain elements, elements with an attribute, elements with text around): 160 levels
/// of the costliest must stay under half of a 2 MiB stack (otherwise S-SHARED: a weight per
/// native level in the shared guard). Measured (w10-h1, 2026-12-08): see the progress log.
#[test]
fn stack_bytes_per_native_level() {
    let n = 120;
    let shapes: Vec<(&str, String)> = vec![
        ("elements", nested(n)),
        (
            "attributes",
            format!("{}x{}", "<a b=\"c\">".repeat(n), "</a>".repeat(n)),
        ),
        (
            "text",
            format!("{}x{}", "t<a>".repeat(n), "</a>t".repeat(n)),
        ),
    ];
    let results = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            shapes
                .into_iter()
                .map(|(name, input)| {
                    let s = run_content(&input, 100_000);
                    let ok = !s.has_error() && s.gap.is_none() && s.pos.byte_idx() == input.len();
                    let (bytes, depth) = per_level(s.depth_marks.as_deref().unwrap_or(&[]));
                    (name, ok, bytes, depth)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the measuring thread panicked"));
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let mut worst = 0usize;
    for (name, ok, bytes, depth) in &results {
        eprintln!("html depth ({profile}): {name}: {bytes} bytes per level over {depth} levels");
        assert!(ok, "{name}");
        assert_eq!(*depth, n, "{name}: one guard level per element");
        worst = worst.max(*bytes);
    }
    eprintln!(
        "html depth ({profile}): worst {worst} bytes per level; {DEFAULT_MAX_DEPTH} levels use {}",
        DEFAULT_MAX_DEPTH * worst
    );
    assert!(DEFAULT_MAX_DEPTH * worst <= (2 << 20) / 2);
}

/// G-DEPTH (unit): elements nested 2 x 160 on a 2 MiB thread end at the named `DepthLimit` gap,
/// not a crash; 159 levels parse whole.
#[test]
fn the_native_limit_stops_before_the_stack_ends() {
    let outcome = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let deep = run_content(&nested(2 * DEFAULT_MAX_DEPTH), DEFAULT_MAX_DEPTH);
            let within = run_content(&nested(DEFAULT_MAX_DEPTH - 1), DEFAULT_MAX_DEPTH);
            let (error, pos) = (within.has_error(), within.pos.byte_idx());
            (deep.gap, within.gap, error, pos)
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the deep run panicked"));
    assert_eq!(outcome.0, Some(EngineGap::DepthLimit(DEFAULT_MAX_DEPTH)));
    assert_eq!(
        (outcome.1, outcome.2, outcome.3),
        (None, false, 7 * (DEFAULT_MAX_DEPTH - 1) + 1)
    );
}

/// Real Lean on the stored programs gives the stored answers (`OXILEAN_LEAN_BIN`, one Lean
/// process per step directory: run with `--test-threads=1`); skipped with the named message
/// without the variable.
#[test]
fn answers_regenerate() {
    let lean = std::env::var_os(lean_variable(FAMILY));
    let results = regenerate_family(&family_dir(), &answers_of(FAMILY), lean.as_deref())
        .unwrap_or_else(|e| panic!("{e}"));
    for (step, result) in results {
        match result {
            Regenerated::Skipped(reason) => eprintln!("{FAMILY}/{step}: {reason}"),
            Regenerated::Same {
                r_lines,
                other_lines,
            } => {
                eprintln!("{FAMILY}/{step}: regenerated, {r_lines} R lines, {other_lines} others");
            }
            Regenerated::Differs(e) => panic!("{FAMILY}/{step}: {e}"),
        }
    }
}
