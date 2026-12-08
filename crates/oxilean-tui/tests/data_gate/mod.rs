//! Whether the test data of this crate's tests is here (GK-M14).
//!
//! The published package leaves out the test data (the shared fixtures `../oxilean-elab/tests/fixtures/steps`, `tests/golden` and `tests/streams`): those directories are
//! excluded in `Cargo.toml`. A test that needs them calls [`absent`] first and returns when it
//! says so:
//!
//! - all directories present: `false`, the test runs;
//! - a directory missing outside the repository (the crate unpacked from its package): one
//!   message on stderr, `true`, the test passes without checking anything (skipped);
//! - a directory missing inside the repository (the workspace manifest next to the crates
//!   names this crate): a panic, so a lost fixture directory fails the run instead of silently
//!   skipping it.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// The directories the tests read, relative to the crate directory.
const DATA_DIRS: &[&str] = &[
    "../oxilean-elab/tests/fixtures/steps",
    "tests/golden",
    "tests/streams",
];

/// The crate directory.
fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Whether the crate sits in the OxiLean repository: the workspace manifest two levels up
/// lists this crate.
fn in_repository(crate_dir: &Path) -> bool {
    let manifest = crate_dir.join("../../Cargo.toml");
    std::fs::read_to_string(manifest)
        .is_ok_and(|text| text.contains("[workspace]") && text.contains("\"crates/oxilean-tui\""))
}

/// Whether the calling test must skip, because its data is not here (see the module
/// documentation). Panics when the data is missing inside the repository.
pub fn absent() -> bool {
    let dir = crate_dir();
    let missing: Vec<&str> = DATA_DIRS
        .iter()
        .copied()
        .filter(|d| !dir.join(d).is_dir())
        .collect();
    if missing.is_empty() {
        return false;
    }
    if in_repository(&dir) {
        panic!(
            "test data missing inside the repository: {} (under {})",
            missing.join(", "),
            dir.display()
        );
    }
    eprintln!(
        "skipped: the test data {} is not in the published package of oxilean-tui; run the tests \
         from the OxiLean repository",
        missing.join(", ")
    );
    true
}
