//! Whether the shared step fixtures (`crates/oxilean-elab/tests/fixtures/steps`) are here, for
//! the tests that read them (GK-M14). The published package of this crate does not contain
//! another crate's files: a test that needs the fixtures calls [`absent`] first and returns when
//! it says so. Outside the repository that is a skip with one message on stderr; inside the
//! repository (the workspace manifest next to the crates names this crate) a missing directory
//! panics, so it fails the run instead of being skipped.

use std::path::{Path, PathBuf};

/// The crate directory.
fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Whether the crate sits in the OxiLean repository.
fn in_repository(crate_dir: &Path) -> bool {
    std::fs::read_to_string(crate_dir.join("../../Cargo.toml"))
        .is_ok_and(|text| text.contains("[workspace]") && text.contains("\"crates/oxilean-parse\""))
}

/// Whether the calling test must skip because the shared step fixtures are not here. Panics
/// when they are missing inside the repository.
pub(crate) fn absent() -> bool {
    let dir = crate_dir();
    let steps = dir.join("../oxilean-elab/tests/fixtures/steps");
    if steps.is_dir() {
        return false;
    }
    if in_repository(&dir) {
        panic!(
            "test data missing inside the repository: {}",
            steps.display()
        );
    }
    eprintln!(
        "skipped: the shared step fixtures of oxilean-elab are not in the published package of \
         oxilean-parse; run the tests from the OxiLean repository"
    );
    true
}
