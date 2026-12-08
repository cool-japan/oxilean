//! **The planted faults of the native family `html`** (gate G-ORC of the W10 native design,
//! decision N2.6; gate G-DEPTH (unit), N3.5; step H1). Feature `instrument-faults`.
//!
//! Each fault is an `EngineFault::Native { family: "html", fault }` id asked in
//! `src/native/html/parsers.rs` (`oxilean_syntax::native::html::parsers::FAULTS`, one per
//! native). The cases each must break were written before its first run (2026-12-08, progress
//! log of w10-h1) from real Lean's answers (`cases.out`), not from the code under test. The
//! guard fault (`guard`/`removed`, step 0's) is run on a 1 GiB thread: without the guard the
//! nesting 2 x 160 completes with no gap, so the assertion of G-DEPTH fails.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::cases::{read_dir, OUT_FILE};
use harness::oracle::{parse_answers, replay, Outcome};
use oxilean_syntax::engine::core_env::{core_engine, CoreEngine};
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::faults::{GUARD, REMOVED};
use oxilean_syntax::native::html::parsers::{self, FAMILY, FAULTS};
use oxilean_syntax::parser::{
    run_parser_fn, EngineGap, InputContext, ParserModuleContext, ParserState, DEFAULT_MAX_DEPTH,
};
use oxilean_syntax::syntax::BytePos;
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

/// Per fault, the cases of `html/AH1` it must break (written before the first run):
///
/// * `raw-symbol-end-unchecked`: **amended after the first run** (2026-12-08): the list
///   written before it was `h-raw-start-past-end-empty` (`rawSymbol ""` past the end), a case
///   the shared harness refuses (it leaves `rawSymbol`'s default arguments out, S-SHARED of
///   step H1), so it cannot differ. The run broke 19 cases, every one with `end=`; the list is
///   now the five with `end=0`, where Lean's bound `j ≤ c.endPos` (`Html/Syntax.lean:154`)
///   fails every non-empty symbol of an element or interpolation (the answers show the
///   end-of-input errors) and `c.extract` alone would match it;
/// * `text-message-swapped`: the 16 cases whose answer is the error `expected HTML text`;
/// * `comment-bang-gt-allowed`: the 10 cases whose answer is `HTML comment may not contain
///   '--!>'`;
/// * `pfm-eoi-expected-dropped`: the 16 cases whose answer is `unexpected end of input;
///   expected tag name` or `… attribute name` (only `satisfyCharFn` of `tagName`/`attrName`
///   gives them);
/// * `quot-depth-dropped` (the fault N7 names): the depth-0 cases `$x`, `$x:content`, `$(x)`,
///   `$_`, whose answer is text and whose antiquotation would be as long (`takeLongest` keeps
///   the antiquotation then);
/// * `item-message-swapped`: the 8 cases whose answer is `expected HTML content`.
const BROKEN: &[(&str, &[&str])] = &[
    (
        parsers::RAW_SYMBOL_END_UNCHECKED,
        &[
            "h-elem-end-limit-zero",
            "h-item-lt-end-zero",
            "h-content-end-limit-zero-lt",
            "h-content-end-limit-zero-brace",
            "h-item-brace-end-zero",
        ],
    ),
    (
        parsers::TEXT_MESSAGE_SWAPPED,
        &[
            "h-text-lbrace-first",
            "h-text-rbrace-first",
            "h-text-lt-first",
            "h-text-nul-first",
            "h-text-ctl-01",
            "h-text-ctl-1f",
            "h-text-del",
            "h-text-c1-9f-first",
            "h-text-nonchar-fdd0-first",
            "h-text-nonchar-10ffff-first",
            "h-text-mb-after-brace",
            "h-text-start-offset-fail",
            "h-text-pending-fail",
            "h-item-rbrace",
            "h-item-rbrace-start",
            "h-item-rbrace-eoi-after",
        ],
    ),
    (
        parsers::COMMENT_BANG_GT_ALLOWED,
        &[
            "h-comment-bang-gt",
            "h-comment-bang-gt-dashes",
            "h-comment-bang-gt-start",
            "h-comment-bang-gt-direct",
            "h-comment-mb-before-bang",
            "h-comment-pending-bang",
            "h-comment-bang-endpos-straddle",
            "h-comment-bang-endpos-straddle-2",
            "h-comment-long-bang",
            "h-content-comment-bang-error",
        ],
    ),
    (
        parsers::PFM_EOI_EXPECTED_DROPPED,
        &[
            "h-tag-empty",
            "h-tag-start-eoi",
            "h-tag-start-past-end",
            "h-tag-pending-eoi",
            "h-tag-end-limit-first",
            "h-tag-end-zero",
            "h-attr-empty",
            "h-attr-pending-eoi",
            "h-content-lt-eoi",
            "h-content-lt-eoi-after-text",
            "h-content-element-close-eoi",
            "h-item-lt-eoi",
            "h-item-lt-eoi-start",
            "h-elem-close-eoi",
            "h-elem-no-tag",
            "h-content-end-after-lt",
        ],
    ),
    (
        parsers::QUOT_DEPTH_DROPPED,
        &[
            "h-content-q0-plain",
            "h-content-q0-kind",
            "h-content-q0-nested",
            "h-content-q0-underscore",
        ],
    ),
    (
        parsers::ITEM_MESSAGE_SWAPPED,
        &[
            "h-item-close",
            "h-item-close-bare",
            "h-item-close-start",
            "h-item-close-mb",
            "h-item-lt-slash-end-zero",
            "h-item-pending-close",
            "h-item-lt-slash-after-start",
            "h-item-lt-slash-then-more",
        ],
    ),
];

/// The ids of the cases of `html/AH1` whose line differs from real Lean's.
fn different() -> BTreeSet<String> {
    let dir = common::fixtures_dir()
        .join("native")
        .join("html")
        .join("AH1");
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    results
        .iter()
        .filter(|(_, outcome)| matches!(outcome, Outcome::Different(..)))
        .map(|(case, _)| case.id.clone())
        .collect()
}

/// Every fault of the family has its list, and every list is broken by its fault; with no
/// fault on, no case differs.
#[test]
fn each_fault_breaks_its_cases() {
    let listed: BTreeSet<&str> = BROKEN.iter().map(|(f, _)| *f).collect();
    let declared: BTreeSet<&str> = FAULTS.iter().copied().collect();
    assert_eq!(listed, declared, "a list per planted fault");
    assert_eq!(different(), BTreeSet::new(), "no fault");
    for (fault, ids) in BROKEN {
        let broken = with_fault(
            EngineFault::Native {
                family: FAMILY,
                fault,
            },
            different,
        );
        eprintln!("html/{fault}: {} cases differ: {broken:?}", broken.len());
        let missing: Vec<&&str> = ids.iter().filter(|id| !broken.contains(**id)).collect();
        assert_eq!(
            missing,
            Vec::<&&str>::new(),
            "{fault}: expected but not broken"
        );
    }
}

fn engine() -> &'static CoreEngine {
    static ENGINE: OnceLock<CoreEngine> = OnceLock::new();
    ENGINE.get_or_init(|| core_engine().unwrap_or_else(|e| panic!("the shipped grammar: {e}")))
}

/// G-DEPTH's planted fault: the native guard removed (`guard`/`removed`), the content
/// `<a>`ⁿ`x</a>`ⁿ nested 2 x 160 on a 1 GiB thread completes with no gap; with the guard it
/// stops at the named `DepthLimit` gap. The assertion "a gap" is red under the fault.
#[test]
fn guard_removed_lets_the_nesting_run() {
    let run = |faulty: bool| {
        std::thread::Builder::new()
            .stack_size(1 << 30)
            .spawn(move || {
                let n = 2 * DEFAULT_MAX_DEPTH;
                let input = format!("{}x{}", "<a>".repeat(n), "</a>".repeat(n));
                let go = || {
                    let f = parsers::content_fn().unwrap_or_else(|e| panic!("{e}"));
                    let e = engine();
                    let mut s = ParserState::new(&input, BytePos::new(0));
                    s.max_depth = DEFAULT_MAX_DEPTH;
                    run_parser_fn(
                        &f,
                        InputContext::new(&input, "<input>"),
                        ParserModuleContext::new(Arc::new(e.env.clone())),
                        e.env.state.token_table(),
                        &mut s,
                    );
                    let (error, pos) = (s.has_error(), s.pos.byte_idx());
                    (s.gap, error, pos)
                };
                if faulty {
                    with_fault(
                        EngineFault::Native {
                            family: GUARD,
                            fault: REMOVED,
                        },
                        go,
                    )
                } else {
                    go()
                }
            })
            .unwrap_or_else(|e| panic!("spawn: {e}"))
            .join()
            .unwrap_or_else(|_| panic!("the deep run panicked"))
    };
    let (gap, _, _) = run(false);
    assert_eq!(
        gap,
        Some(EngineGap::DepthLimit(DEFAULT_MAX_DEPTH)),
        "with the guard"
    );
    let (gap, error, pos) = run(true);
    let n = 2 * DEFAULT_MAX_DEPTH;
    assert_eq!(
        (gap, error, pos),
        (None, false, 7 * n + 1),
        "without the guard"
    );
}
