//! **The gates of task 2.2, the context tracker and the mode-G driver**, over the whole gold
//! dump ([`gold::context`], [`gold::source`], [`gold::gates`]).
//!
//! Run `context_causes` first: it writes the cause lists (every reason outside the engine why a
//! command may differ, each decided by a rule from data, never from gold's `ns`, `open` or
//! `effects`, nor from the tracker's issues) and the origin lists to
//! `OXILEAN_SYNTAX_OUT/w8d-context/`, with the classes' origins and sizes pinned.
//! `context_gates` reads them back and measures, in one pass, the checks of [`gold::gates`]:
//! ns/open, effects, choice order, Verso, removal (a fork at every command plus the two-cut
//! prefix cross-check), the derived start position, the comparison through
//! `CommandParser::parse_command` (stand-in, echo, echo with one atom changed), the snapshot
//! the parser receives against gold's state (token table, kind sets, never empty), activations
//! (with the in-file registrations by position) and `open … in` activation through
//! `ParserEnv::activate_scoped`. `context_snapshot_timing` times the per-command snapshot work
//! and checks the incremental tables against `build_tables` on states with entries.
//!
//! `context_engine` (phase 3b, G-h, G-j) is the same pass with the engine hooked in
//! ([`gold::engine`]): every header and every command is also parsed by
//! [`oxilean_syntax::engine::EngineFrontend`] from the snapshot the driver prepared, on a thread
//! with a big stack (the depth limit raised in proportion, decision (a) of the engine), and
//! gated (W9 instrument 2, K1): 443,238 commands, none different, none with an error where Lean
//! has none, no end position different, 9,308 headers identical are expectations; since phase
//! 3d also no command at a gap outside phase 3e (the class read from the dump's `opaque.tsv`,
//! its size an expectation) and the timing gate of the plan (a mean of at most 1,500
//! microseconds per command, setup, headers, preparation, parse and effects together, and no
//! command over 2 seconds; the parts are reported, the 20 slowest commands written to
//! `context-engine-engine-slowest.tsv`); the 443,238 identical commands (every command, since
//! W10), the commands of every gap by name (all 0), the nesting depths and the 566 constants the
//! base compiler evaluates
//! are pinned (`context-engine-engine-commands.tsv` has every command); every W8 gate of the pass
//! must still hold. With the feature `instrument-faults`, `context_engine_fault` runs it once
//! with the engine fault named by `OXILEAN_ENGINE_FAULT` (G-i on the corpus) and asserts the
//! expectations it breaks by name ([`engine_fault_caught`]); `fault_parser_of_stack_gap` and
//! `fault_slow_engine` are the planted faults of the two gates of phase 3d. (The pass
//! `fault_native_stacks_tag_ported` of W10 step S0c2, the planted fault of gate G-NOCHANGE, was
//! removed at the merge of the native family `crossref`, 2026-12-08: that merge ported its host
//! `Mathlib.CrossRef.stacksTagNoAntiquot`, and the per-merge gate G-BASE replaces the no-change
//! pass; see `oxilean_syntax::native::faults`.)
//!
//! Every gate fails when a variable it needs is missing. Run the passes one at a time
//! (`--exact <name>`).
//!
//! Planted faults of the driver, of the parsers' information, of the constant table and of the
//! cause lists are here; each asserts which expectations it breaks, by name, and that every
//! other holds ([`gold::table::Gate::assert_caught`]). The tracker's planted faults need the
//! feature `instrument-faults` and are in `tests/gold_faults.rs`:
//!
//! * `fault_reads_tree_under_test`: the tracker elaborates the tree of the command under test
//!   before preparing it;
//! * `fault_peek_alias`: for `Batteries.Tactic.Alias.alias` commands the driver reads the tree
//!   under test and sets `doc.verso` from it;
//! * `fault_copy_kind`: the driver copies gold's kind of the command under test into the
//!   options;
//! * `fault_class_inflation`: one command more in a class than its rule gives;
//! * `fault_info_absent`: every entry filed without information (the driver before W8
//!   leftovers L1);
//! * `fault_info_drop_one_token`: one token removed from one record's information;
//! * `fault_dynamic_quotations`: the enclosing `open … in` ignored, the file's constants known
//!   from the start, an empty constant table (the driver before L3), no definition of
//!   `Lean.Parser.Term.matchAltExpr` (the grammar dump before W9).

mod gold;

use gold::builder::InfoPlant;
use gold::context::{doc_comments, DriverFault, FileRecords};
use gold::dynquot::DynQuotFault;
use gold::gates::{candidates, fault, measure, measure_with, setup, write_causes, Plant};
use gold::reader::{GoldFile, SetCache};
use gold::report::check;
use oxilean_syntax::env::resolve_namespace;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::OpenDecl;

#[test]
#[ignore = "reads the gold dump, the grammar dump v2 and the module graph; writes the cause lists"]
fn context_causes() {
    let s = setup();
    write_causes(&s).finish();
}

#[test]
#[ignore = "reads the gold dump, the grammar dump v2, the module graph and the cause lists"]
fn context_gates() {
    let s = setup();
    measure(&s, "context-gates", Plant::NONE, true).0.finish();
}

/// The stack of the thread of the engine pass, and the depth limit it allows: the release
/// build's worst stack use per category level measured by `tests/engine_depth.rs` is 3,597
/// bytes (debug 5,956); the limit leaves a factor of four.
const ENGINE_STACK: usize = 1 << 30;
const ENGINE_MAX_DEPTH: usize = ENGINE_STACK / (4 * 6_000);

/// The constants the base compiler of the toolchain layer evaluates in the pass (pinned; 546 in
/// the merged W9a run, 547 since phase 3c: the `def` record `mkCategoryAntiquotParser` that the
/// category antiquotation evaluates, `engine::quotation`; 557 since phase 3d: the toolchain
/// parser constants that only dynamic quotations name, evaluated by `parserOfStack`'s
/// `evalParserConst`; 566 since the W10 family `html`: the nine parser constants of
/// `Lean.Html.Syntax` (`attr`, `attrName`, `attrVal`, `element`, `elementWith`, `interp`,
/// `interpMany`, `interpWith`, `tagName`) that its natives name; the names are written to
/// `<pass>-base-constants.list`).
const BASE_CONSTANTS: u64 = 566;

/// What each engine fault breaks in the engine pass over gold, by name (W9 instrument 2, K1;
/// the counts of the 3b runs, `w9-3b-work/out/w8d-context/context-engine-fault-*`):
///
/// * `LongestMatchFirstOnTie` (the first of equally long candidates instead of a choice node):
///   5,738 commands different, every one a tree difference; no end position moves.
/// * `IndexWrongIdentBehavior` (identifiers indexed under the exchanged behaviour): 173,810
///   different (136,992 with an error where Lean has none, 36,818 trees), 137,038 end positions
///   different, and commands move between gaps.
/// * `TrailingIgnoresLhsPrec` (a trailing candidate starts with `lhsPrec = maxPrec`, so
///   `checkLhsPrec` never refuses a left-hand side): 39 commands different (38 trees, 1 with an
///   error where Lean has none), 32 end positions different. Phase 3b expected more than 10,000;
///   the grammar says why it is 39. The fault removes only `checkLhsPrec`'s refusal; `checkPrec`
///   (the context's precedence against the trailing parser's own) still refuses. A trailing
///   parser `T` reaches a left-hand side `L` in an outer loop only after every inner loop (the
///   loops of `L`'s last argument, which run at that argument's precedence) did not take it;
///   when `checkPrec` refused it there, `T`'s precedence is below the argument's, and for the
///   `infixl`/`infixr`/`infix` notations (`lhs:p op rhs:p+1`, `lhs:p+1 op rhs:p`,
///   `lhs:p+1 op rhs:p+1`) the only refusal `checkLhsPrec` adds in the outer loop is an
///   operator `T` of `L`'s own level that needs `lhsPrec = level + 1` (a non-associative or
///   right-associative operator after one of the same level): `a ≤ b = c`,
///   `a || b <||> c`. Lean refuses those, so valid source has them only where an open-ended
///   argument (a `fun` body, the argument of `<|`) ends in such an operator and the operator
///   is then taken by an enclosing loop whose left-hand side has a higher `lhsPrec` (`fun` is
///   `leading_parser:maxPrec`, `do` `:argPrec`): 5 commands (`Mathlib/Lean/Name.lean` 3 and 8
///   and `Mathlib/Tactic/Find.lean` 10, `(do … pure <| a || b) <||> c`;
///   `Mathlib/Data/Finset/NatAntidiagonal.lean` 22 and 24, `(fun a ↦ a.fst ≤ k) = …`). The
///   other refusal is application (`app` is `trailing_parser:leadPrec:maxPrec`): after a
///   left-hand side built by a `leadPrec` parser whose last part ended without taking the next
///   token, chiefly a `by` block (`byTactic` is `leading_parser:leadPrec`), Lean refuses to
///   apply it to what follows; with the fault it does when the next token can start an argument
///   at a column `checkColGt` accepts: in Mathlib the next `_ ≤ …` step of a `calc` indented
///   deeper than its first step (32 commands) and the next `fun` argument after an argument
///   `fun _ _ => by simp …` (2: `Mathlib/RingTheory/MvPolynomial/Expand.lean` 6,
///   `Mathlib/RingTheory/TensorProduct/Basic.lean` 178): the other 34 commands, each with
///   gold's `byTactic` node where the first difference is. Every other left-hand side
///   either has `lhsPrec ≥` the operator's requirement or was already refused by `checkPrec`,
///   which the fault leaves alone; that is why the count is small.
fn engine_fault_caught(fault: &str) -> Vec<&'static str> {
    use gold::engine::checks;
    use gold::table::PINS_MOVED;
    match fault {
        // Phase 3c (G-n), written before the first run. The quotation depth is read by
        // `evalInsideQuot`, which changes nothing without the bootstrapping option (no file of
        // the corpus sets it), and by the native Html content parser (`Lean/Data/Html/
        // Syntax.lean:518`, a gap until phase 3e): a key without it can change no command
        // today, so the pass must hold (the brief's "> 0 commands" is impossible by Lean's
        // source; the unit oracle `q-cache-key-depth` catches the fault). Once Html is
        // implemented this expectation may have to change.
        "ParserCacheKeyWithoutQuotDepth" => vec![],
        // Amended after the first run (w9-3c, 2026-12-02): the prediction written before it
        // ("a category parsed twice at one position, once inside a `withForbidden` region and
        // once outside, answers the other's result": rows different, different, tree, end
        // different, pins moved) did not occur: the first run changed no command (0 rows
        // different from the run with caches on, every pin held). The regions of the
        // toolchain (`termBeforeDo`, `unless`, the `for`/`while` declarations, the definition
        // signatures with `given`/`requires`/`ensures`/`throws`, `derivingClass` with `for`)
        // never meet a parse of the same parser at the same position outside them with another
        // result in the dump. The quotation oracle `q-cache-key-forbidden` catches the fault.
        "ParserCacheKeyWithoutForbidden" => vec![],
        // Written before its first complete run (the only earlier one was stopped before it
        // printed a number): no command changes. `context_engine_token_cache_off` keeps every
        // row: with the token cache off every token is read again and the forbidden atoms
        // (`mkTokenAndFixPos`) and identifiers (`identFn`) are refused there, so no command of
        // the dump takes a forbidden token from the cache, and a hit that checks the forbidden
        // atom refuses nothing. The oracle `bypass-atom` (`engine_prims.out`) catches the fault.
        "TokenCacheChecksForbidden" => vec![],
        // The key without the precedence (0 for every call): a category parsed at one position
        // under two precedences answers the second call with the first call's result. Amended
        // after the first run (w9-3c, 2026-12-02): the prediction also named "error where Lean
        // has none" and "end position: different" (a longer or shorter result taken at an
        // argument or an operand); measured, the fault changes 33 commands
        // ([`FAULT_ROWS_DIFFERENT`]), each only inside its tree with Lean's end and no error:
        // the two calls meet where two candidates of a longest match both parse the same
        // operand at different precedences, so the difference shows in a `choice` node (28
        // commands, 26 of them in `Mathlib/Analysis/SpecialFunctions/Elliptic/Weierstrass.lean`)
        // or in the node of a notation whose alternatives do (`Vector3`'s `::`, the set-builder
        // notation, `ᘁ`).
        "ParserCacheKeyWithoutPrec" => vec![
            checks::BASELINE_DIFFERENT,
            checks::DIFFERENT,
            checks::TREE,
            PINS_MOVED,
        ],
        // Phase 3d (E-r), written before the first run: `parserOfStack` a named gap again, as
        // before 3d: the commands with a dynamic quotation stop at it (the gap outside phase
        // 3e), and the pins move (that gap's 0, the identical commands, the commands of the
        // gaps the quoted bodies reach, the constants the base compiler evaluates).
        "ParserOfStackGap" => vec![checks::GAP_OUTSIDE_3E, PINS_MOVED],
        // Phase 3d (E-s), written before the first run: 1.6 ms more for every command and 2.1 s
        // more for the first: the mean passes 1,500 microseconds and one command 2 seconds;
        // nothing else changes (no pin is a time).
        "SlowEngine" => vec![checks::TIMING_MEAN, checks::TIMING_OVER_2S],
        // GK-8 (the W9 gatekeeper). Written before the first run: the leading substring of
        // every token over the token. No parser reads it, so every tree, message, end and pin
        // stays; the rule `leading` breaks in every checked command. (The first fault of GK-8,
        // every trailing substring one byte short, changes trees too, because the parsers read
        // the trailing substring; it is kept as `TrailingSpanShort`, and this one isolates the
        // position rules.)
        "LeadingSpanOverToken" => vec![checks::POSITIONS],
        // GK-8, the gatekeeper's wording (a moved trailing span): every trailing substring one
        // byte short. Written from its first measured run (w9c-fixes, 2026-12-06, logged; the
        // prediction before it, "only the position rules", was wrong): the parsers read the
        // trailing substring, so 274,498 commands differ (263,596 with an error where Lean has
        // none, 10,902 in the tree), 273,688 ends move, 155,257 commands break a position rule,
        // and the pins move.
        "TrailingSpanShort" => vec![
            checks::DIFFERENT,
            checks::ERROR_WHERE_NONE,
            checks::TREE,
            checks::END_DIFFERENT,
            checks::POSITIONS,
            PINS_MOVED,
        ],
        "LongestMatchFirstOnTie" => vec![checks::DIFFERENT, checks::TREE, PINS_MOVED],
        "TrailingIgnoresLhsPrec" | "IndexWrongIdentBehavior" => vec![
            checks::DIFFERENT,
            checks::ERROR_WHERE_NONE,
            checks::TREE,
            checks::END_DIFFERENT,
            PINS_MOVED,
        ],
        other => panic!("OXILEAN_ENGINE_FAULT: unknown engine fault {other}"),
    }
}

/// The engine faults and switches whose pass is compared row by row with the run without them
/// (`context-engine-engine-commands.tsv`, written by `context_engine` in the same output
/// directory, which must run first): those of phase 3c (G-n, the caches). (W10 step S0c2 had
/// added the planted fault of gate G-NOCHANGE, `NativeStacksTagPorted`; removed with its host at
/// the merge of the family `crossref`.)
const CACHE_PASSES: [&str; 7] = [
    "NoParserCache",
    "NoTokenCache",
    "NoCaches",
    "ParserCacheKeyWithoutQuotDepth",
    "ParserCacheKeyWithoutForbidden",
    "TokenCacheChecksForbidden",
    "ParserCacheKeyWithoutPrec",
];

/// The cache switches of G-n: not defects. With either cache (or both) off every command must
/// give the row it gives with both on (written before the first run: Lean's caches are a pure
/// optimisation of the parses the corpus makes; the two behaviours of a cache hit that a
/// re-parse does not have, recovered errors not reported again and the forbidden-token bypass of
/// the token cache, are expected to occur in no corpus command).
const CACHE_SWITCHES: [&str; 3] = ["NoParserCache", "NoTokenCache", "NoCaches"];

/// The planted faults whose pass must change rows, with the number of rows that differ from
/// the run without the fault: an expectation of the pass besides [`engine_fault_caught`]
/// (`ParserCacheKeyWithoutPrec` pinned at its first run, 2026-12-02; the brief's other three
/// cache faults change no row and have the expectation 0 of the gate itself; W10 step S0c2's
/// `NativeStacksTagPorted`, 537, was removed with its host at the merge of the family
/// `crossref`).
const FAULT_ROWS_DIFFERENT: [(&str, u64); 1] = [("ParserCacheKeyWithoutPrec", 33)];

/// The cache switches that turn the parser cache off: their depth decades are pinned to
/// [`gold::engine::pinned::DEPTH_DECADES_PARSER_CACHE_OFF`] (amended after their first run:
/// 846 commands nest deeper without the hits, none of them changes its row).
const PARSER_CACHE_OFF: [&str; 2] = ["NoParserCache", "NoCaches"];

/// The engine pass (see the module documentation), `fault` switched on in its thread: the
/// gate holds, or with a fault exactly [`engine_fault_caught`] fails. A cache switch of
/// [`CACHE_SWITCHES`] must leave the gate holding, with every row equal to the run with caches
/// on; a fault of [`CACHE_PASSES`] that [`engine_fault_caught`] expects to break nothing must
/// too.
fn engine_pass(name: &'static str, fault: Option<&'static str>) {
    let handle = std::thread::Builder::new()
        .stack_size(ENGINE_STACK)
        .spawn(move || {
            // Phase 3d (E-s): the setup is a part of the timing gate (amortized over the
            // commands).
            let setup_started = std::time::Instant::now();
            let s = setup();
            let base = s
                .dump
                .base_parsers()
                .expect("the engine pass needs a format-2 dump (OXILEAN_GRAMMAR_ROOT)");
            let frontend = oxilean_syntax::engine::EngineFrontend::from_compiler(
                base.compiler(),
                &oxilean_syntax::grammar::embedded::builtin_tokens(),
            )
            .expect("the module header compiles")
            .with_max_depth(ENGINE_MAX_DEPTH);
            let mut run = gold::engine::EngineRun::new(frontend, &s.out, name, &s.dump.root);
            run.set_setup_micros(
                u64::try_from(setup_started.elapsed().as_micros()).unwrap_or(u64::MAX),
            );
            if let Some(f) = fault.filter(|f| CACHE_PASSES.contains(f)) {
                let baseline = s.out.join("context-engine-engine-commands.tsv");
                run = run.with_baseline(&s.out, name, &baseline);
                eprintln!("{name}: {f} compared with {}", baseline.display());
            }
            if fault.is_some_and(|f| PARSER_CACHE_OFF.contains(&f)) {
                // Rule amended after the first run (w9-3c): without the parser cache the
                // engine descends where a hit would have answered, so its depth decades are
                // pinned to their own measured values; the rows must still equal the baseline.
                run = run.with_depth_pins(&gold::engine::pinned::DEPTH_DECADES_PARSER_CACHE_OFF);
            }
            if fault.is_some_and(|f| CACHE_SWITCHES.contains(&f)) {
                // Rule amended at the merge of the two W9 tracks (2026-12-06), before the first
                // run of the merged tree: the timing gate of phase 3d (E-s) is about the engine
                // as it ships, with Lean's two caches on. With a cache switched off the engine
                // repeats parses that neither Lean nor the shipped crate repeats; the full run
                // of phase 3d measured `CongrTheorems.lean#22` at 1.26-1.29 s with the parser
                // cache off and 1.98 s with both caches off (16 ms under the limit of 2 s), so
                // the expectation would decide by the load of the machine. These three passes
                // keep their own expectation (every row equal to the run with caches on) and
                // write their times as notes; `context_engine` and every planted fault keep
                // the timing expectations.
                run = run.without_timing_expectations();
            }
            let mut pass = move || {
                let (mut gate, _) = measure_with(&s, name, Plant::NONE, false, Some(&mut run));
                gate.pin(
                    "base compiler: constants evaluated",
                    BASE_CONSTANTS,
                    u64::try_from(base.evaluated_count()).unwrap_or(u64::MAX),
                );
                // Phase 3d: the names, so that a moved pin can be explained by name (a diff of
                // two passes' lists).
                let list = s.out.join(format!("{name}-base-constants.list"));
                let mut text = base.evaluated_names().join("\n");
                text.push('\n');
                std::fs::write(&list, text).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
                if let Some((f, rows)) =
                    FAULT_ROWS_DIFFERENT.iter().find(|(f, _)| fault == Some(*f))
                {
                    gate.expect(
                        &format!("{f}: rows different from the run without the fault (pinned)"),
                        *rows,
                        run.baseline_different,
                    );
                }
                match fault {
                    Some(f) if CACHE_SWITCHES.contains(&f) => {
                        gate.note(format!("engine cache switch: {f}"));
                        gate.finish();
                    }
                    Some(f) => {
                        gate.note(format!("engine fault: {f}"));
                        let caught = engine_fault_caught(f);
                        if caught.is_empty() {
                            gate.note(format!("{f}: expected to change no command"));
                            gate.finish();
                        } else {
                            gate.assert_caught(&caught);
                        }
                    }
                    None => gate.finish(),
                }
            };
            match fault {
                None => pass(),
                Some(f) => with_engine_fault(f, pass),
            }
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"));
    if handle.join().is_err() {
        panic!("{name}: the engine pass failed (see above)");
    }
}

#[cfg(feature = "instrument-faults")]
fn with_engine_fault(name: &str, body: impl FnOnce()) {
    use oxilean_syntax::engine::faults::{with_fault, EngineFault};
    let fault = match name {
        "LongestMatchFirstOnTie" => EngineFault::LongestMatchFirstOnTie,
        "TrailingIgnoresLhsPrec" => EngineFault::TrailingIgnoresLhsPrec,
        "IndexWrongIdentBehavior" => EngineFault::IndexWrongIdentBehavior,
        "NoParserCache" => EngineFault::NoParserCache,
        "NoTokenCache" => EngineFault::NoTokenCache,
        "NoCaches" => EngineFault::NoCaches,
        "ParserCacheKeyWithoutQuotDepth" => EngineFault::ParserCacheKeyWithoutQuotDepth,
        "ParserCacheKeyWithoutForbidden" => EngineFault::ParserCacheKeyWithoutForbidden,
        "TokenCacheChecksForbidden" => EngineFault::TokenCacheChecksForbidden,
        "ParserCacheKeyWithoutPrec" => EngineFault::ParserCacheKeyWithoutPrec,
        "ParserOfStackGap" => EngineFault::ParserOfStackGap,
        "SlowEngine" => EngineFault::SlowEngine,
        "LeadingSpanOverToken" => EngineFault::LeadingSpanOverToken,
        "TrailingSpanShort" => EngineFault::TrailingSpanShort,
        other => panic!("OXILEAN_ENGINE_FAULT: unknown engine fault {other}"),
    };
    with_fault(fault, body);
}

#[cfg(not(feature = "instrument-faults"))]
fn with_engine_fault(name: &str, _body: impl FnOnce()) {
    panic!("engine fault {name}: needs the feature instrument-faults");
}

#[test]
#[ignore = "reads the gold dump, the grammar dump v2, the module graph and the cause lists; parses every command with the engine"]
fn context_engine() {
    engine_pass("context-engine", None);
}

/// Phase 3d, E-r, planted fault: `parserOfStack` a named gap again (the gate "no gap outside
/// phase 3e" and the pins must catch it).
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "a planted engine fault over the whole gold dump"]
fn fault_parser_of_stack_gap() {
    engine_pass(
        "context-engine-fault-ParserOfStackGap",
        Some("ParserOfStackGap"),
    );
}

/// Phase 3d, E-s, planted fault: a slow engine (the timing gate's two thresholds must catch
/// it).
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "a planted engine fault over the whole gold dump"]
fn fault_slow_engine() {
    engine_pass("context-engine-fault-SlowEngine", Some("SlowEngine"));
}

/// GK-8 (the W9 gatekeeper), planted fault: the leading substring of every token over the
/// token (the position rules of the engine pass must catch it; nothing else may change).
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "a planted engine fault over the whole gold dump"]
fn fault_leading_span_over_token() {
    engine_pass(
        "context-engine-fault-LeadingSpanOverToken",
        Some("LeadingSpanOverToken"),
    );
}

/// GK-8 (the W9 gatekeeper), planted fault: every trailing substring one byte short (caught by
/// the position rules and, since the parsers read the trailing, by the tree comparison).
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "a planted engine fault over the whole gold dump"]
fn fault_trailing_span_short() {
    engine_pass(
        "context-engine-fault-TrailingSpanShort",
        Some("TrailingSpanShort"),
    );
}

#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "as context_engine, with the engine fault OXILEAN_ENGINE_FAULT switched on"]
fn context_engine_fault() {
    let fault = std::env::var("OXILEAN_ENGINE_FAULT")
        .unwrap_or_else(|_| panic!("OXILEAN_ENGINE_FAULT names the engine fault"));
    let name: &'static str = Box::leak(format!("context-engine-fault-{fault}").into_boxed_str());
    let fault: &'static str = Box::leak(fault.into_boxed_str());
    engine_pass(name, Some(fault));
}

/// Phase 3c, G-n: `context_engine` with the parser cache off (never answered from, never
/// stored into; `withCacheFn` otherwise unchanged): every row equal to the run with caches on.
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "as context_engine with the parser cache off; compared with the context_engine run"]
fn context_engine_parser_cache_off() {
    engine_pass("context-engine-NoParserCache", Some("NoParserCache"));
}

/// Phase 3c, G-n: `context_engine` with the token cache off.
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "as context_engine with the token cache off; compared with the context_engine run"]
fn context_engine_token_cache_off() {
    engine_pass("context-engine-NoTokenCache", Some("NoTokenCache"));
}

/// Phase 3c, G-n: `context_engine` with both caches off.
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "as context_engine with both caches off; compared with the context_engine run"]
fn context_engine_caches_off() {
    engine_pass("context-engine-NoCaches", Some("NoCaches"));
}

/// Phase 3c, G-n, planted fault: the parser-cache key without the quotation depth.
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "a planted cache fault over the whole gold dump"]
fn fault_cache_key_without_quot_depth() {
    engine_pass(
        "context-engine-fault-ParserCacheKeyWithoutQuotDepth",
        Some("ParserCacheKeyWithoutQuotDepth"),
    );
}

/// Phase 3c, G-n, planted fault: the parser-cache key without the forbidden tokens.
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "a planted cache fault over the whole gold dump"]
fn fault_cache_key_without_forbidden() {
    engine_pass(
        "context-engine-fault-ParserCacheKeyWithoutForbidden",
        Some("ParserCacheKeyWithoutForbidden"),
    );
}

/// Phase 3c, G-n, planted fault: a token from the token cache checked against the forbidden
/// tokens (Lean's `tokenFn` does not check a cached token).
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "a planted cache fault over the whole gold dump"]
fn fault_token_cache_checks_forbidden() {
    engine_pass(
        "context-engine-fault-TokenCacheChecksForbidden",
        Some("TokenCacheChecksForbidden"),
    );
}

/// Phase 3c, G-n, planted fault: the parser-cache key without the precedence. The fault of the
/// cache gate that the dump exercises: its rows must differ from the run with caches on.
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "a planted cache fault over the whole gold dump"]
fn fault_cache_key_without_prec() {
    engine_pass(
        "context-engine-fault-ParserCacheKeyWithoutPrec",
        Some("ParserCacheKeyWithoutPrec"),
    );
}

/// R10 (1): every `dynamicQuot` node's identifier resolved by `resolve_parser_name` of the
/// driver's snapshot in the command's context, exactly once, agreeing with gold's quoted
/// subtree ([`gold::dynquot`]).
#[test]
#[ignore = "reads the gold dump, the grammar dump v2 (with the const records) and the module graph"]
fn gate_dynamic_quotations() {
    let s = setup();
    gold::dynquot::gate(&s, "gate-dynamic-quotations", DynQuotFault::None).finish();
}

/// The dynamic-quotation gate's planted faults must break exactly the expectations named.
#[test]
#[ignore = "planted faults of the dynamic-quotation gate over the gold dump"]
fn fault_dynamic_quotations() {
    use gold::dynquot::check::{
        AGREE, ALIAS, DISAGREE, IN_FILE_CONSTS, NO_DEFINITION, PARSER, UNRESOLVED,
    };
    let s = setup();
    let faults: [(&str, DynQuotFault, &[&str]); 4] = [
        (
            "fault-dynquot-outer-opens-only",
            DynQuotFault::OuterOpensOnly,
            &[UNRESOLVED, AGREE, PARSER],
        ),
        (
            "fault-dynquot-own-constants-from-start",
            DynQuotFault::OwnConstantsFromStart,
            &[IN_FILE_CONSTS],
        ),
        (
            "fault-dynquot-empty-const-table",
            DynQuotFault::EmptyConstTable,
            &[UNRESOLVED, AGREE, DISAGREE, IN_FILE_CONSTS, PARSER, ALIAS],
        ),
        (
            "fault-dynquot-no-matchaltexpr-definition",
            DynQuotFault::NoMatchAltExprDefinition,
            &[PARSER, NO_DEFINITION, AGREE, DISAGREE],
        ),
    ];
    for (name, fault, breaks) in faults {
        gold::dynquot::gate(&s, name, fault).assert_caught(breaks);
    }
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_reads_tree_under_test() {
    let s = setup();
    fault(
        &s,
        "fault-reads-tree-under-test",
        Plant {
            driver: DriverFault::ReadTreeUnderTest,
            ..Plant::NONE
        },
        // W9 instrument: the tree under test also moves the pinned reported counts and the
        // entries the `open … in` activations add (the reference itself still agrees).
        &[
            check::NS_OPEN,
            check::REMOVAL_IDENTICAL,
            check::REMOVAL_READS,
            gold::reference::check::OPEN_IN_REF_ENTRIES,
            gold::table::PINS_MOVED,
        ],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_peek_alias() {
    let s = setup();
    fault(
        &s,
        "fault-peek-alias",
        Plant {
            driver: DriverFault::PeekKind("Batteries.Tactic.Alias.alias"),
            ..Plant::NONE
        },
        &[check::REMOVAL_IDENTICAL, check::REMOVAL_READS],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_copy_kind() {
    let s = setup();
    fault(
        &s,
        "fault-copy-kind",
        Plant {
            driver: DriverFault::CopyKind,
            ..Plant::NONE
        },
        &[check::REMOVAL_IDENTICAL, check::REMOVAL_READS],
    );
}

#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_class_inflation() {
    let s = setup();
    let size = check::class_size("generated-namespace");
    fault(
        &s,
        "fault-class-inflation",
        Plant {
            inflate_class: true,
            ..Plant::NONE
        },
        &[size.as_str()],
    );
}

/// L1: entries filed without information (the instrument before W8 leftovers): every token
/// table is empty, so the token comparison and the non-empty assertion fail; the per-record
/// comparisons of I3 and the `open … in` reference of I1 fail too; kinds, choices and the
/// agreement of the two `open … in` routes do not depend on the information and hold.
#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_info_absent() {
    let s = setup();
    fault(
        &s,
        "fault-info-absent",
        Plant {
            info: InfoPlant::Absent,
            ..Plant::NONE
        },
        // W9 instrument: every record's information differs from its stored record (I3), the
        // `open … in` entries from the reference (I1), and the mean token count moves.
        &[
            check::SNAPSHOT_TOKENS,
            check::EMPTY_TOKEN_TABLE,
            gold::reference::check::RECORD_TOKENS,
            gold::reference::check::RECORD_FIRST,
            gold::reference::check::RECORD_FILING,
            gold::reference::check::RECORD_FILED,
            gold::reference::check::OPEN_IN_REF_AGREE,
            gold::reference::check::OPEN_IN_REF_DISAGREE,
            gold::table::PINS_MOVED,
        ],
    );
}

/// L1: one token removed from one record's information (the record and token chosen by the
/// rule of `BaseParsers::lone_token`): the snapshot's token table misses it wherever that
/// record is active.
#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_info_drop_one_token() {
    let s = setup();
    let lone = gold::builder::BaseParsers::lone_token(&s.dump);
    eprintln!("fault-info-drop-one-token: {lone:?}");
    assert!(lone.is_some(), "the rule of lone_token finds no record");
    fault(
        &s,
        "fault-info-drop-one-token",
        Plant {
            info: InfoPlant::DropOneToken,
            ..Plant::NONE
        },
        // W9 instrument: the record's tokens differ from its stored list (I3); the mean token
        // count moves.
        &[
            check::SNAPSHOT_TOKENS,
            gold::reference::check::RECORD_TOKENS,
            gold::table::PINS_MOVED,
        ],
    );
}

/// I5: the header states the pass's cache serves equal the scratch builds, for every file.
#[test]
#[ignore = "builds every file's header state twice over the whole gold dump"]
fn header_cache_proof() {
    let s = setup();
    gold::headers::proof_pass(&s, "header-cache-proof", gold::headers::HeaderMode::Keyed).finish();
}

/// I5's planted fault: header states keyed by gold's header pair alone and served without the
/// file's own times. The digests differ (and the cache's counts move).
#[test]
#[ignore = "a planted fault of the header cache over the whole gold dump"]
fn fault_header_cache_by_pair() {
    let s = setup();
    gold::headers::proof_pass(
        &s,
        "fault-header-cache-by-pair",
        gold::headers::HeaderMode::ByPair,
    )
    .assert_caught(&[gold::headers::proof::DIFFERENT, gold::table::PINS_MOVED]);
}

/// I3 (W8 leftovers check, F4): a token another `builtin` record also carries removed from one
/// record's information (the rule of `BaseParsers::shared_token`). Gold's token set is a union
/// and holds; the per-record comparison with the dump's stored tokens fails.
#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_info_drop_shared_token() {
    let s = setup();
    let planted = gold::builder::BaseParsers::shared_token(&s.dump);
    eprintln!("fault-info-drop-shared-token: {planted:?}");
    assert!(
        planted.is_some(),
        "the rule of shared_token finds no record"
    );
    fault(
        &s,
        "fault-info-drop-shared-token",
        Plant {
            info: InfoPlant::DropSharedToken,
            ..Plant::NONE
        },
        &[gold::reference::check::RECORD_TOKENS],
    );
}

/// I3 (F4): a token of another `builtin` record added to one record's information (the rule of
/// `BaseParsers::added_token`): gold's union holds, the per-record comparison fails.
#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_info_add_existing_token() {
    let s = setup();
    let planted = gold::builder::BaseParsers::added_token(&s.dump);
    eprintln!("fault-info-add-existing-token: {planted:?}");
    assert!(planted.is_some(), "the rule of added_token finds no record");
    fault(
        &s,
        "fault-info-add-existing-token",
        Plant {
            info: InfoPlant::AddExistingToken,
            ..Plant::NONE
        },
        &[gold::reference::check::RECORD_TOKENS],
    );
}

/// I1 (W8 leftovers check, F1): the entries activations add are built without information.
/// Both routes of the `open … in` check share the builder and agree; the reference from the
/// dump's scoped records does not.
#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_activation_absent() {
    let s = setup();
    fault(
        &s,
        "fault-activation-absent",
        Plant {
            info: InfoPlant::ActivationAbsent,
            ..Plant::NONE
        },
        &[
            gold::reference::check::OPEN_IN_REF_AGREE,
            gold::reference::check::OPEN_IN_REF_DISAGREE,
        ],
    );
}

/// I1: one entry an activation would add dropped from one command's scoped index (the first
/// command of the pass whose `open … in` adds an entry). Both routes see the same index and
/// agree; the reference does not, at exactly that command.
#[test]
#[ignore = "a planted fault over the whole gold dump"]
fn fault_drop_activated_entry() {
    let s = setup();
    fault(
        &s,
        "fault-drop-activated-entry",
        Plant {
            drop_activated: true,
            ..Plant::NONE
        },
        &[
            gold::reference::check::OPEN_IN_REF_AGREE,
            gold::reference::check::OPEN_IN_REF_DISAGREE,
        ],
    );
}

#[test]
#[ignore = "reads the gold dump, the grammar dump v2 and the module graph; times the snapshots"]
fn context_snapshot_timing() {
    let s = setup();
    gold::timing::snapshot_timing(&s, "context-snapshot-timing", Plant::NONE).finish();
}

#[test]
fn doc_comment_reading_follows_set_option_in() {
    use oxilean_syntax::canon::read_tree;
    use oxilean_syntax::parser::Options;
    let doc = |body: &str| {
        format!("(Lean.Parser.Command.docComment \"/--\" (Lean.Parser.Command.{body} \"x -/\"))")
    };
    let text = format!(
        "(Lean.Parser.Command.in (Lean.Parser.Command.set_option \"set_option\" doc.verso [] \"true\") \"in\" (Lean.Parser.Command.declaration (Lean.Parser.Command.declModifiers [{}] [] [] [] [] [] []) x))",
        doc("versoCommentBody")
    );
    let tree = read_tree(&text).expect("a tree").syntax;
    let mut out = Vec::new();
    doc_comments(&tree, &Options::new(), &Name::anonymous(), &mut out);
    assert_eq!(out.len(), 1);
    assert!(out[0].predicted && out[0].actual);
    let plain = read_tree(&doc("commentBody")).expect("a tree").syntax;
    let mut out = Vec::new();
    doc_comments(&plain, &Options::new(), &Name::anonymous(), &mut out);
    assert!(!out[0].predicted && !out[0].actual);
}

/// L8: gold's `open` strings go through the library's single `resolve_namespace`: newest first,
/// a simple declaration that hides the name takes no part, `open _root_` (`[anonymous]`) opens
/// the root namespace, and `_root_.X` is looked up from the root (and still through the open
/// declarations, as Lean's `resolveNamespaceUsingOpenDecls` does).
#[test]
fn gold_open_strings_resolve_through_the_library() {
    use gold::scoped::gold_open_decls;
    let open: Vec<String> = ["[anonymous]", "A", "B hiding [X]", "y → A.y"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let decls = gold_open_decls(&open);
    assert_eq!(
        decls.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["y → A.y", "B hiding [X]", "A", "[anonymous]"]
    );
    let namespaces = ["X", "A.X", "B.X", "C.X", "_root_.X"].map(Name::dotted);
    let is_ns = |n: &Name| namespaces.contains(n);
    let found = resolve_namespace(&is_ns, &Name::dotted("C"), &decls, &Name::dotted("X"));
    let shown: Vec<String> = found.iter().map(ToString::to_string).collect();
    // Scope: `C.X`; then `A.X` and `X` (via `[anonymous]`); `B.X` is hidden.
    assert_eq!(shown, ["C.X", "A.X", "X"]);
    let rooted = resolve_namespace(
        &is_ns,
        &Name::dotted("C"),
        &decls,
        &Name::dotted("_root_.X"),
    );
    let shown: Vec<String> = rooted.iter().map(ToString::to_string).collect();
    // The scope search ends at the root with `_root_` removed: `X`; the open declarations
    // add `[anonymous] ++ _root_.X` (a namespace here).
    assert_eq!(shown, ["X", "_root_.X"]);
}

#[test]
fn open_candidates_cover_scope_and_simple_opens() {
    let open = [OpenDecl::Simple {
        ns: Name::dotted("O"),
        except: vec![],
    }];
    let c = candidates(&Name::dotted("A.B"), &open, &Name::dotted("X"));
    let shown: Vec<String> = c.iter().map(|n| n.to_string()).collect();
    assert_eq!(shown, ["A.B.X", "A.X", "X", "O.X"]);
}

/// L4 (and R8): a scoped entry of the file itself exists from its registering command on, the
/// command whose lines hold the record's position. Before it (`open NS in …` at command 0)
/// activating `NS` adds nothing; once command 1 (line 2, the record's `cmd_line`) is answered
/// the entry is in the scoped index, and gold listing it right after is an entry active at
/// once. Its parser carries the information compiled from its record. Built on a minimal dump
/// (the embedded toolchain grammar and a per-file dump) and gold file in a temporary directory.
#[test]
fn an_in_file_scoped_entry_exists_from_its_registering_command() {
    use gold::dump::DumpRoot;
    use gold::source::{ConstPlant, FileConsts, StateSource};
    use oxilean_syntax::grammar::embedded;
    use oxilean_syntax::module::ModuleOrder;
    let root = std::env::temp_dir().join(format!("oxilean-syntax-l4-{}", std::process::id()));
    let (dump_dir, gold_dir) = (root.join("dump"), root.join("gold"));
    let write = |path: std::path::PathBuf, text: &str| {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(&path, text).expect("written");
    };
    write(dump_dir.join("core.jsonl"), embedded::CORE_JSONL);
    write(dump_dir.join("core.aliases.jsonl"), embedded::CORE_ALIASES);
    write(dump_dir.join("core.consts.jsonl"), embedded::CORE_CONSTS);
    write(
        dump_dir.join("core.mappings.jsonl"),
        embedded::CORE_MAPPINGS,
    );
    write(dump_dir.join("mathlib.jsonl"), "");
    let scoped = r#"{"attr_kind":"scoped","cat":"term","cmd_kind":"Lean.Parser.Command.notation","cmd_line":2,"decl":"NS.«term⊠»","end_line":2,"file":"F.lean","filed":"tokens","first_tokens":{"k":"tokens","toks":["⊠"]},"kind":"NS.«term⊠»","leading":true,"lhs_prec":null,"line":2,"module":"F","ns":"NS","origin":"descr","package":"mathlib","prec":1024,"prio":1000,"refs":[],"reg_index":0,"reg_module":"F","scope":"scoped","tokens":["⊠"],"tree":{"c":"node","kind":"NS.«term⊠»","p":{"c":"symbol","val":"⊠"},"prec":1024},"tree_form":"descr","type":"parser"}"#;
    let header = r#"{"file":"F.lean","format":2,"import_failed":false,"lean_version":"4.37.0-rc1","mode":"full","module":"F","rerun_reasons":[],"stats":{"commands":4,"defs":0,"errors":[],"parsers":1,"seconds":0.1},"type":"header"}"#;
    write(
        dump_dir.join("local").join("packages").join("F.jsonl"),
        &format!("{header}\n{scoped}\n"),
    );
    write(gold_dir.join("_allkindsets").join("e.txt"), "");
    let command = |i: usize, line: usize, akind_add: &str| {
        format!(
            r#"{{"i":{i},"kind":"k","range":[0,0],"line":{line},"col":0,"end_line":{line},"ns":"","open":[],"tok_add":[],"tok_del":[],"kind_add":[],"kind_del":[],"akind_add":[{akind_add}],"akind_del":[],"cat_add":[],"cat_del":[],"elab":true,"tree":""}}"#
        )
    };
    write(
        gold_dir.join("F.jsonl"),
        &[
            r#"{"file":"F.lean","module":"F","is_module":false,"imports":[],"import_failed":false,"header_range":[0,0],"header_tree":"","mode":"full","allkindset":"e","categories":["term"]}"#.to_owned(),
            command(0, 1, ""),
            command(1, 2, ""),
            command(2, 3, r#""term:NS.«term⊠»""#),
            command(3, 4, ""),
        ]
        .join("\n"),
    );
    let dump = DumpRoot::load(&dump_dir);
    let records = FileRecords::load(GoldFile::open(&gold_dir, &gold_dir.join("F.jsonl")));
    let mut sets = SetCache::new(&gold_dir, 4);
    let mut source = StateSource::new(
        &dump,
        &records.key,
        &records.header,
        ModuleOrder::default(),
        FileConsts::none(),
        ConstPlant::None,
        InfoPlant::None,
        &mut sets,
    );
    let ns = Name::mk_simple("NS");
    let (term, tok) = (
        Name::mk_simple("term"),
        Name::from_display("NS.«term⊠»").expect("a name"),
    );
    let view = records.view();
    // Command 0 is `open NS in …`: the tracker activates NS for command 1's state.
    source.step(view.pre(0), &[]);
    source.register_answered(0, 1, 1);
    source.step(view.pre(1), std::slice::from_ref(&ns));
    assert!(
        !source.state.contains(&term, &tok),
        "activated before its registration"
    );
    assert_eq!(source.last_check.wrong, 0);
    assert!(source.scoped.entries(&ns).is_empty());
    // Command 1 (line 2) registers it.
    source.register_answered(1, 2, 2);
    assert_eq!(source.registrations.registered, 1);
    assert_eq!(source.scoped.entries(&ns).len(), 1);
    source.step(view.pre(2), &[]);
    assert_eq!(source.last_check.active_at_registration, 1);
    assert_eq!(source.last_check.named_before_registration, 0);
    assert_eq!(source.last_check.missed, 0);
    assert_eq!(
        source.builder.info(&term, &tok).err(),
        None,
        "the record compiles"
    );
    assert!(source.state.contains(&term, &tok));
    assert!(
        source.state.token_table().contains("⊠"),
        "the entry carries its compiled information"
    );
    assert_eq!(source.filing_failures, 0);
    assert!(source.unregistered().is_empty());
    std::fs::remove_dir_all(&root).ok();
}
