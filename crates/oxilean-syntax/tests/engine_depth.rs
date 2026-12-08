//! **The stack use of the engine per nesting level** (decision (a) of `oxilean_syntax::engine`).
//!
//! Lean has no depth limit of its own; the engine recurses on the Rust stack and stops at
//! `ParserState::max_depth` category levels with `EngineGap::DepthLimit`. This test measures
//! what one level costs on the stack and checks that the default limit fits a default thread
//! stack with room to spare.
//!
//! Phase 3b: one level is the **real chain** between two category calls: `categoryParser` of
//! the toolchain environment ([`oxilean_syntax::engine::core_env::core_engine`]): the Pratt
//! parser, the index, the longest match over the candidates, the compiled records of the
//! shipped grammar. The depth guard records the address of a local per level
//! ([`ParserState::depth_marks`]); the measurement is taken on a thread with a big stack, over
//! several shapes of nesting, and the largest cost per level counts.
//!
//! * `stack_bytes_per_level`: prints the bytes per level of each shape and the depth the
//!   default thread stack allows; requires [`DEFAULT_MAX_DEPTH`] levels of the costliest shape to
//!   use at most half of [`DEFAULT_THREAD_STACK`]. Writes the numbers to
//!   `OXILEAN_SYNTAX_OUT` when it is set.
//! * `the_limit_stops_before_the_stack_ends`: twice the default depth of parentheses on a
//!   thread with the default stack size ends with the named gap `DepthLimit`, not a crash; a
//!   nesting within the limit parses.

use oxilean_syntax::engine::core_env::{core_engine, CoreEngine};
use oxilean_syntax::engine::gaps::category_parser_fn;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    run_parser_fn, EngineGap, InputContext, ParserModuleContext, ParserState, DEFAULT_MAX_DEPTH,
};
use oxilean_syntax::syntax::BytePos;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// The stack Rust gives a spawned thread by default (`std::thread`), and the main thread's
/// minimum on the platforms of the tests.
const DEFAULT_THREAD_STACK: usize = 2 << 20;

/// The stack of the measuring thread.
const MEASURE_STACK: usize = 256 << 20;

fn engine() -> &'static CoreEngine {
    static ENGINE: OnceLock<CoreEngine> = OnceLock::new();
    ENGINE.get_or_init(|| core_engine().expect("the shipped grammar builds"))
}

/// Runs `termParser 0` on `input` with the given depth limit, recording the depth marks.
fn run(input: &str, max_depth: usize) -> ParserState {
    let e = engine();
    let f = category_parser_fn(Name::mk_simple("term"), 0);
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

fn parens(n: usize) -> String {
    format!("{}x{}", "(".repeat(n), ")".repeat(n))
}

/// A shape of nesting: its name and the input of `n` nested levels.
type Shape = (&'static str, fn(usize) -> String);

/// The shapes of nesting measured.
fn shapes() -> Vec<Shape> {
    vec![
        ("parens", parens),
        ("lists", |n| format!("{}1{}", "[".repeat(n), "]".repeat(n))),
        ("funs", |n| format!("{}x", "fun x => ".repeat(n))),
        ("app-args", |n| {
            format!("{}x{}", "f (".repeat(n), ")".repeat(n))
        }),
        ("anonymous-ctor", |n| {
            format!("{}x{}", "⟨".repeat(n), "⟩".repeat(n))
        }),
        ("plus-right", |n| {
            format!("{}x{}", "a + (".repeat(n), ")".repeat(n))
        }),
    ]
}

/// Bytes per level of one shape: the lowest address recorded at each depth, from the first to
/// the last depth, divided by the number of levels between them.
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

#[test]
fn stack_bytes_per_level() {
    let n = 120;
    let results = std::thread::Builder::new()
        .stack_size(MEASURE_STACK)
        .spawn(move || {
            shapes()
                .into_iter()
                .map(|(name, make)| {
                    let s = run(&make(n), 100_000);
                    let ok = !s.has_error() && s.gap.is_none();
                    let (bytes, depth) = per_level(s.depth_marks.as_deref().unwrap_or(&[]));
                    (name, ok, bytes, depth, s.error_msg.map(|e| e.to_string()))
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
    let mut lines = Vec::new();
    let mut worst = 0usize;
    for (name, ok, bytes, depth, error) in &results {
        assert!(ok, "{name}: {error:?}");
        worst = worst.max(*bytes);
        let line = format!(
            "{profile}\t{name}\t{bytes} bytes per level\t{depth} levels\t{} levels in {DEFAULT_THREAD_STACK} bytes",
            DEFAULT_THREAD_STACK / (*bytes).max(1)
        );
        eprintln!("engine depth: {line}");
        lines.push(line);
    }
    eprintln!(
        "engine depth ({profile}): worst {worst} bytes per level; DEFAULT_MAX_DEPTH = \
         {DEFAULT_MAX_DEPTH} uses {} bytes",
        DEFAULT_MAX_DEPTH * worst
    );
    if let Some(dir) = std::env::var_os("OXILEAN_SYNTAX_OUT") {
        let path = std::path::Path::new(&dir).join(format!("engine_depth_{profile}.txt"));
        std::fs::write(&path, lines.join("\n") + "\n")
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
    assert!(
        DEFAULT_MAX_DEPTH * worst <= DEFAULT_THREAD_STACK / 2,
        "DEFAULT_MAX_DEPTH levels need {} bytes, more than half of \
         {DEFAULT_THREAD_STACK}",
        DEFAULT_MAX_DEPTH * worst
    );
}

#[test]
fn the_limit_stops_before_the_stack_ends() {
    let outcome = std::thread::Builder::new()
        .stack_size(DEFAULT_THREAD_STACK)
        .spawn(|| {
            let deep = run(&parens(2 * DEFAULT_MAX_DEPTH), DEFAULT_MAX_DEPTH);
            let within = run(&parens(DEFAULT_MAX_DEPTH - 1), DEFAULT_MAX_DEPTH);
            let (error, pos) = (within.has_error(), within.pos.byte_idx());
            (deep.gap, within.gap, error, pos)
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the deep run panicked"));
    let (deep_gap, within_gap, within_error, within_pos) = outcome;
    assert_eq!(deep_gap, Some(EngineGap::DepthLimit(DEFAULT_MAX_DEPTH)));
    assert_eq!(within_gap, None);
    assert!(!within_error);
    assert_eq!(within_pos, 2 * (DEFAULT_MAX_DEPTH - 1) + 1);
}
