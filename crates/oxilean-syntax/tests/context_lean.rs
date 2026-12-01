//! The real-Lean fixtures of the context tracker and of the mode-G driver's gates, and their
//! regeneration (W8 leftovers, L5).
//!
//! * `r5_open_root`, `r7_open`, `r7_open2`, `r13_open_hiding`, `r16_scopes` (`tests/fixtures/`):
//!   small toolchain-only files whose output is what the tracker's unit tests in
//!   `src/env/context/tests.rs` replay (open declarations, namespaces, scopes, options). Each
//!   `.out` holds Lean's output followed by the line `<name> exit <code>`.
//! * `open_in_parse_time`: which inner `open … in` forms make a scoped token available to the
//!   parser (read by `tests/study_fixtures.rs`); its `.out` is Lean's output alone.
//! * `parser_const_kinds`: the kinds of the two parser constants the grammar dump has no
//!   definition of (read by the dynamic-quotation gate, `tests/gold/dynquot.rs`).
//!
//! The hermetic tests check that each fixture is present with its recorded output; the
//! `#[ignore]` tests run `OXILEAN_LEAN_BIN` on each file (one process per file, toolchain imports
//! only) and require exactly the recorded output, and fail without the variable.

mod common;

use common::{fixtures_dir, required_var, run_lean_any_exit};

/// The tracker's fixtures: recorded with the `<name> exit <code>` trailer.
const WITH_EXIT: [&str; 5] = [
    "r5_open_root",
    "r7_open",
    "r7_open2",
    "r13_open_hiding",
    "r16_scopes",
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
#[ignore = "runs real Lean (OXILEAN_LEAN_BIN) once per tracker fixture"]
fn tracker_fixtures_are_what_real_lean_prints() {
    let lean = required_var(common::ENV_LEAN_BIN);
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
#[ignore = "runs real Lean (OXILEAN_LEAN_BIN) on open_in_parse_time.lean"]
fn open_in_parse_time_is_what_real_lean_prints() {
    let lean = required_var(common::ENV_LEAN_BIN);
    let (text, code) = run_lean_any_exit(&lean, "open_in_parse_time.lean");
    assert_eq!(code, 1, "the fixture has parse errors");
    assert_eq!(text, recorded("open_in_parse_time"));
}

#[test]
#[ignore = "runs real Lean (OXILEAN_LEAN_BIN) on parser_const_kinds.lean"]
fn parser_const_kinds_is_what_real_lean_prints() {
    let lean = required_var(common::ENV_LEAN_BIN);
    let (text, code) = run_lean_any_exit(&lean, "parser_const_kinds.lean");
    assert_eq!(code, 0, "{text}");
    assert_eq!(text, recorded("parser_const_kinds"));
}
