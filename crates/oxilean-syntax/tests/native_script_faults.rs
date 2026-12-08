//! **The planted faults of the native family `script`** (gate G-ORC and gate G-CACHE-UNIT of
//! the W10 native design, decisions N2.6 and N7; step P1). Each fault is an
//! `EngineFault::Native { family, fault }` id switched on under the feature
//! `instrument-faults`; the cases it must break were written before its first run (progress
//! log of P1) from real Lean's answers and Lean's sources, not from the code under test.
//!
//! * `script` / `align-off-by-one` ([`ALIGN_OFF_BY_ONE`], `src/native/script/script_fn.rs`):
//!   `align` maps every position through an alignment entry after the first one byte further
//!   (N7: "align off by one (every case with a multi-byte superscript)").
//! * `nested` / `shares-cache` (step 0's fault of `run_nested`): the inner run of
//!   `scriptFnNoAntiquot` gets the outer state's cache.
//!
//! **Amended after the first run** (2026-12-08, progress log of P1). The witnesses written
//! before it were the author's `script-cache-collision-token*` cases (the orchestrator's
//! decision); none of them broke. Read with Lean's `tokenFn` (`Lean/Parser/Basic.lean`: the
//! token cache holds only the LAST token read, `updateTokenCache`): in `atomic (symbol "ᵃ" >>
//! symbol "!")` on `"ᵃᵇ"` the second `symbol` reads the token `ᵇ` (a token of the environment:
//! the `T` line of the answers lists it), so the cache starts at 3, not 0, and the inner
//! `ident` at inner position 0 does not hit it; in `-token-many` the inner reads at 0 and 2
//! replace the entry before position 4 is read. So these cases cannot witness the fault in
//! Lean's semantics either (reported). The author's `script-cache-collision-lookahead*` cases
//! run the term category, which the harness evaluates with the toolchain's categories only:
//! they already differ without the fault (a shared defect, reported). The witnesses below are
//! the seven cases the fault breaks, each a real collision: a token read at the script's own
//! start before the inner run (the antiquotation's `$` token of `withAntiquotFn`, a preceding
//! token parser whose entry starts where the inner `ident` reads, or an outer `ident` at 0),
//! read from real Lean's answers and the case file after the run.
//!
//! **Porter's witnesses** (step P1, second agent; written into the progress log BEFORE the run):
//! `sc-port-cache-token-eoi` and `-eoi-ws` of `cases-port.tsv` are the token-cache collision
//! the author meant: `atomic (symbol "ᵃ" >> symbol "!")` on `"ᵃ"` (or `"ᵃ  "`) leaves the token
//! `ᵃ` cached at start 0, because the second `symbol` meets the end of the input and `tokenFn`
//! returns `mkEOIError` without touching the cache (`Lean/Parser/Basic.lean`, `tokenFn`); the
//! inner `ident` of the script then reads at inner position 0. Real Lean: `ok`, `(K.sup ᵃ)`.
//! With a shared cache the inner `ident` gets the outer atom `ᵃ` and fails.
//! `script` is a Mathlib family: real Lean's answers are corpus side
//! (`$OXILEAN_NATIVE_ORACLES/script/AP1/cases.out`); without the variable both tests print the
//! named skip and pass.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::cases::{read_dir, OUT_FILE};
use harness::oracle::{parse_answers, replay, Outcome};
use harness::steps::SKIP_NO_NATIVE_ORACLES;
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::faults::{NESTED, SHARES_CACHE};
use oxilean_syntax::native::script::script_fn::{ALIGN_OFF_BY_ONE, SCRIPT};
use std::collections::BTreeSet;

/// The cases of `script/AP1` the fault `align-off-by-one` must break: real Lean answers `ok`
/// for each, and each has a character whose image has another UTF-8 size (`sc-sz-shrink21`:
/// 2 → 1 bytes, `sc-sz-shrink31`: 3 → 1, `sc-sz-grow12`: 1 → 2), so `align` maps the token's
/// end through a second alignment entry (`Superscript.lean:136-137`).
const ALIGN_WITNESSES: &[&str] = &["sc-sz-shrink21", "sc-sz-shrink31", "sc-sz-grow12"];

/// The cases of `script/AP1` the fault `shares-cache` breaks (measured at the first run; see
/// the amendment in the module documentation).
const CACHE_WITNESSES: &[&str] = &[
    "sc-aq-special-dollar-only",
    "sc-aq-special-dollar-only-eoi-ws",
    "sc-aq-special-fails-antiquot",
    "sc-aq-special-inner-error",
    "sc-prefix-ctx-lhsprec",
    "sc-prefix-ctx-lhsprec-ws",
    "sc-seq-prev-stack-error",
    "sc-port-cache-token-eoi",
    "sc-port-cache-token-eoi-ws",
];

/// The ids of the cases of `script/AP1` that are identical to real Lean's line, or `None`
/// (with the named skip printed) without `OXILEAN_NATIVE_ORACLES`.
fn identical() -> Option<BTreeSet<String>> {
    let Some(root) = std::env::var_os("OXILEAN_NATIVE_ORACLES") else {
        eprintln!("script faults: {SKIP_NO_NATIVE_ORACLES}");
        return None;
    };
    let dir = common::fixtures_dir()
        .join("native")
        .join("script")
        .join("AP1");
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let out = std::path::PathBuf::from(root)
        .join("script")
        .join("AP1")
        .join(OUT_FILE);
    let text = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    Some(
        results
            .iter()
            .filter(|(_, outcome)| matches!(outcome, Outcome::Identical))
            .map(|(case, _)| case.id.clone())
            .collect(),
    )
}

/// Every witness is identical without the fault and not identical with it.
fn check(fault: EngineFault, witnesses: &[&str]) {
    let Some(before) = identical() else {
        return;
    };
    for id in witnesses {
        assert!(
            before.contains(*id),
            "{id} must be identical without the fault"
        );
    }
    let after = with_fault(fault, identical).unwrap_or_default();
    let broken: Vec<&str> = witnesses
        .iter()
        .copied()
        .filter(|id| !after.contains(*id))
        .collect();
    eprintln!(
        "script faults: {} identical without the fault, {} with it; broken: {:?}",
        before.len(),
        after.len(),
        before.difference(&after).collect::<Vec<_>>()
    );
    assert_eq!(broken, witnesses, "the witnesses the fault must break");
    assert!(
        after.is_subset(&before),
        "the fault makes no case identical"
    );
}

/// G-ORC: `align` off by one breaks the multi-byte cases.
#[test]
fn align_off_by_one_breaks_the_multibyte_cases() {
    check(
        EngineFault::Native {
            family: SCRIPT,
            fault: ALIGN_OFF_BY_ONE,
        },
        ALIGN_WITNESSES,
    );
}

/// G-CACHE-UNIT: the inner run sharing the outer cache breaks the token-cache collisions.
#[test]
fn shares_cache_breaks_the_cache_collisions() {
    check(
        EngineFault::Native {
            family: NESTED,
            fault: SHARES_CACHE,
        },
        CACHE_WITNESSES,
    );
}
