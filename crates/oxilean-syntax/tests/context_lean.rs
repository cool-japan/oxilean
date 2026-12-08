//! The real-Lean fixtures of the context tracker and of the mode-G driver's gates, and their
//! regeneration (W8 leftovers, L5).
//!
//! * `r5_open_root`, `r7_open`, `r7_open2`, `r13_open_hiding`, `r16_scopes`,
//!   `with_weak_namespace_choice` (`tests/fixtures/`): small toolchain-only files whose output
//!   is what the tracker's unit tests in `src/env/context/tests.rs` replay (open declarations,
//!   namespaces, scopes, options; the toolchain's and Mathlib's `with_weak_namespace` and a
//!   command `choice`, W9 instrument 2, K2), and `open_in_elab_tokens`: which `open … in` forms
//!   put a scoped token into the token table the command under `in` is elaborated with
//!   (`hiding` does, `(…)` and `renaming` do not; inside `namespace S3`, `open S1` opens `S3.S1`
//!   only; W9 instrument 2, K5). Each `.out` holds Lean's output followed by the line
//!   `<name> exit <code>`.
//! * `open_in_parse_time`: which inner `open … in` forms make a scoped token available to the
//!   parser (read by `tests/study_fixtures.rs`); its `.out` is Lean's output alone.
//! * `parser_const_kinds`: the kinds of the two parser constants a `dynamicQuot` of the gold
//!   dump names that the grammar dump had no definition of before W9 (`matchAltExpr`,
//!   `bracketedBinderF`); since W9 a test of the dump: `tests/parser_info_lean.rs` requires the
//!   compiled constants to have these kinds.
//!
//! The hermetic tests check that each fixture is present with its recorded output; the
//! regeneration tests run `OXILEAN_LEAN_BIN` on each file (one process per file, toolchain
//! imports only, a few seconds each) and require exactly the recorded output. They follow the
//! crate's convention for short fixture runs (W9 instrument, I4; `src/lib.rs`): they run by
//! default whenever `OXILEAN_LEAN_BIN` is set and print `skipped: …` otherwise.

mod common;

use common::{fixtures_dir, run_lean_any_exit};

/// `OXILEAN_LEAN_BIN`, or `None` after printing why the regeneration is skipped.
fn lean_bin() -> Option<std::ffi::OsString> {
    match std::env::var_os(common::ENV_LEAN_BIN) {
        Some(lean) if !lean.is_empty() => Some(lean),
        _ => {
            eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
            None
        }
    }
}

/// The tracker's fixtures: recorded with the `<name> exit <code>` trailer.
const WITH_EXIT: [&str; 7] = [
    "r5_open_root",
    "r7_open",
    "r7_open2",
    "r13_open_hiding",
    "r16_scopes",
    "with_weak_namespace_choice",
    "open_in_elab_tokens",
];

/// The recorded output of a fixture.
fn recorded(name: &str) -> String {
    let path = fixtures_dir().join(format!("{name}.out"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn every_tracker_fixture_has_its_recorded_output() {
    for name in WITH_EXIT {
        assert!(
            fixtures_dir().join(format!("{name}.lean")).is_file(),
            "{name}.lean"
        );
        let out = recorded(name);
        let last = out.lines().last().unwrap_or_default();
        assert!(
            last.starts_with(&format!("{name} exit ")),
            "{name}.out ends with {last:?}"
        );
    }
}

#[test]
fn tracker_fixtures_are_what_real_lean_prints() {
    let Some(lean) = lean_bin() else { return };
    let mut differ = Vec::new();
    for name in WITH_EXIT {
        let (text, code) = run_lean_any_exit(&lean, &format!("{name}.lean"));
        let got = format!("{text}{name} exit {code}\n");
        if got != recorded(name) {
            eprintln!("{name}: real Lean prints\n{got}");
            differ.push(name);
        }
    }
    assert!(differ.is_empty(), "fixtures that differ: {differ:?}");
}

#[test]
fn open_in_parse_time_is_what_real_lean_prints() {
    let Some(lean) = lean_bin() else { return };
    let (text, code) = run_lean_any_exit(&lean, "open_in_parse_time.lean");
    assert_eq!(code, 1, "the fixture has parse errors");
    assert_eq!(text, recorded("open_in_parse_time"));
}

#[test]
fn parser_const_kinds_is_what_real_lean_prints() {
    let Some(lean) = lean_bin() else { return };
    let (text, code) = run_lean_any_exit(&lean, "parser_const_kinds.lean");
    assert_eq!(code, 0, "{text}");
    assert_eq!(text, recorded("parser_const_kinds"));
}
