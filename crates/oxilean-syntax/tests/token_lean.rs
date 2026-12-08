//! The token reader against real Lean (task 1.3; rules E1-E5, E18 of the engine study).
//!
//! `tests/fixtures/token_cases.txt` holds the inputs; `tests/fixtures/token_fixture.out` holds what
//! Lean v4.37.0-rc1 printed for them with the driver `tests/fixtures/token_fixture.lean`: the token
//! table of `import Lean` (and of each group's commands), the token stream of each input with the
//! full source information of every token, the result of every leaf parser function, the token
//! cache scenarios and the character classes. The tests replay every line against the port in
//! `oxilean_syntax::token`; there is no list of accepted differences.
//!
//! `token_fixture_is_what_real_lean_prints` (ignored: it runs Lean once per group) regenerates the
//! data when `OXILEAN_LEAN_BIN` is set and compares it with the stored file.

#[path = "token/cases.rs"]
mod cases;
mod common;
#[path = "token/regen.rs"]
mod regen;
#[path = "token/replay.rs"]
mod replay;

use oxilean_syntax as ox;

use std::path::PathBuf;
use std::process::Command;

/// The directory for the regenerated data: `OXILEAN_SYNTAX_OUT/token-oracle`, or below the
/// system's temporary directory.
fn work_dir() -> PathBuf {
    let base = std::env::var_os("OXILEAN_SYNTAX_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("oxilean-syntax-out"));
    base.join("token-oracle")
}

#[test]
fn token_reader_matches_real_lean() {
    let report = replay::replay();
    assert!(
        report.problems.is_empty(),
        "the cases and the fixture do not fit:\n{}",
        report.problems.join("\n")
    );
    assert!(
        report.mismatches.is_empty(),
        "{} of {} oracle lines differ from real Lean:\n{}",
        report.mismatches.len(),
        report.total(),
        report.mismatches.join("\n")
    );
    // Every kind of line is there (a truncated fixture must not pass), with the counts of the
    // cases file.
    let count = |tag: &str| report.checked.get(tag).copied().unwrap_or(0);
    assert!(count("LEX") >= 1141, "only {} stream lines", count("LEX"));
    assert!(count("LEAF") >= 63, "only {} leaf lines", count("LEAF"));
    assert!(count("CACHE") >= 21, "only {} cache lines", count("CACHE"));
    assert!(count("CLASS") >= 97, "only {} class lines", count("CLASS"));
    eprintln!("token oracle: {:?}, no difference", report.checked);
}

#[test]
#[ignore = "runs real Lean (OXILEAN_LEAN_BIN) once per group of token_cases.txt"]
fn token_fixture_is_what_real_lean_prints() {
    let lean = common::required_var(common::ENV_LEAN_BIN);
    let groups = cases::read_cases().expect("the cases file is well formed");
    let work = work_dir();
    std::fs::create_dir_all(&work).expect("the work directory can be created");
    let mut outputs = Vec::new();
    for (gi, group) in groups.iter().enumerate() {
        let text = regen::lean_file(group).expect("the group can be written as Lean");
        let stem = format!("g{gi:02}");
        let file = work.join(format!("{stem}.lean"));
        let stdout_file = work.join(format!("{stem}.stdout"));
        // Resumable: a group whose file is unchanged and whose output exists is not run again.
        let unchanged = std::fs::read_to_string(&file).is_ok_and(|old| old == text);
        if unchanged {
            if let Ok(stdout) = std::fs::read_to_string(&stdout_file) {
                outputs.push(stdout);
                continue;
            }
        }
        std::fs::write(&file, &text).expect("the group file can be written");
        let _ = std::fs::remove_file(&stdout_file);
        let output = Command::new(&lean)
            .arg(&file)
            .current_dir(&work)
            .output()
            .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
        let stdout = String::from_utf8(output.stdout).expect("Lean prints UTF-8");
        assert!(
            output.status.success(),
            "Lean failed on group {} ({}): {}\n{}",
            group.name,
            file.display(),
            String::from_utf8_lossy(&output.stderr),
            stdout
        );
        std::fs::write(&stdout_file, &stdout).expect("the output can be saved");
        eprintln!("ran group {gi} {}", group.name);
        outputs.push(stdout);
    }
    let data = regen::assemble(&groups, &outputs).expect("Lean's output assembles");
    let fresh = work.join("token_fixture.out");
    std::fs::write(&fresh, &data).expect("the fixture can be written");
    let stored = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/token_fixture.out"),
    )
    .unwrap_or_default();
    assert!(
        data == stored,
        "tests/fixtures/token_fixture.out differs from what Lean prints now; the fresh data is in {}",
        fresh.display()
    );
}
