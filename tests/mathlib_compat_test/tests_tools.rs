//! Debugging entry points for the Mathlib4 compatibility harness.
//!
//! The tests are `#[ignore]`d and driven by environment variables, so they
//! never run in a normal `cargo test`:
//!
//! - `MATHLIB_COMPAT_PROBE=<file>`: check the Lean 4 declarations in `<file>`
//!   (one per line) and print what the normalizer and the parser made of each.
//! - `MATHLIB_COMPAT_RECHECK=<dump>`: re-check the declarations of a failure
//!   dump written by the summary test (`MATHLIB_COMPAT_DUMP`), without
//!   walking the Mathlib4 checkout again.
//! - `MATHLIB_COMPAT_EXTRACT=<file.lean>`: print the declarations the
//!   extractor finds in one Lean 4 source file.
//!
//! None of them needs a Mathlib4 checkout.

use std::path::PathBuf;

use super::corpus::{
    check_decl, failure_of, failures_tsv, near, read_dumped_decls, CorpusStats, FileReport,
    ParseOutcome,
};
use super::extract::extract_decls;

/// Path named by the environment variable `name`, if it is set and not empty.
pub(super) fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Check each declaration in the file named by `MATHLIB_COMPAT_PROBE`.
///
/// The file holds one Lean 4 declaration per line, in the joined form the
/// extractor produces (a failure dump's `decl` column has that form). Blank
/// lines and lines starting with `--` are skipped. The test only prints; it
/// fails only when the file cannot be read.
#[test]
#[ignore]
fn test_probe_decls() {
    let Some(path) = env_path("MATHLIB_COMPAT_PROBE") else {
        println!("[SKIP] set MATHLIB_COMPAT_PROBE to a file with one Lean 4 declaration per line");
        return;
    };
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let mut stats = CorpusStats::default();
    for decl in text.lines().map(str::trim) {
        if decl.is_empty() || decl.starts_with("--") {
            continue;
        }
        stats.total += 1;
        let (normalized, outcome) = check_decl(decl);
        let failed_at = match &outcome {
            ParseOutcome::Ok => {
                stats.ok += 1;
                println!("[OK]");
                None
            }
            ParseOutcome::Trailing { pos, token } => {
                stats.trailing += 1;
                println!("[LEFTOVER at char {pos}: {token}]");
                Some(*pos)
            }
            ParseOutcome::Error { pos, message } => {
                stats.errors += 1;
                println!("[ERROR at char {pos}: {message}]");
                Some(*pos)
            }
        };
        println!("  lean: {decl}");
        println!("  norm: {normalized}");
        if let Some(pos) = failed_at {
            println!("  near: {}", near(&normalized, pos));
        }
    }
    println!(
        "\nprobe: {} declarations, {} parsed, {} with leftover tokens, {} errors",
        stats.total, stats.ok, stats.trailing, stats.errors
    );
}

/// Re-check the declarations of the failure dump named by
/// `MATHLIB_COMPAT_RECHECK`.
///
/// Prints how many of them parse now. When `MATHLIB_COMPAT_DUMP` is also set,
/// the declarations that still fail are written there in the same format, so
/// the output of one run can be the input of the next.
#[test]
#[ignore]
fn test_recheck_failures() {
    let Some(path) = env_path("MATHLIB_COMPAT_RECHECK") else {
        println!("[SKIP] set MATHLIB_COMPAT_RECHECK to a failure dump");
        return;
    };
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let decls = read_dumped_decls(&text);
    let mut report = FileReport::default();
    for (file, decl) in &decls {
        report.stats.total += 1;
        match failure_of(file, decl) {
            None => report.stats.ok += 1,
            Some(failure) => {
                if failure.trailing {
                    report.stats.trailing += 1;
                } else {
                    report.stats.errors += 1;
                }
                report.failures.push(failure);
            }
        }
    }
    let stats = report.stats;
    println!(
        "recheck: {} declarations from {}: {} parse now, {} still fail ({} with leftover tokens, {} errors)",
        stats.total,
        path.display(),
        stats.ok,
        stats.failed(),
        stats.trailing,
        stats.errors
    );
    if let Some(out) = env_path("MATHLIB_COMPAT_DUMP") {
        std::fs::write(&out, failures_tsv(&[report]))
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
        println!("still-failing declarations written to {}", out.display());
    }
}

/// Print the declarations the extractor finds in the Lean 4 source file
/// named by `MATHLIB_COMPAT_EXTRACT`: one per line, each after its keyword.
///
/// The test only prints; it fails only when the file cannot be read.
#[test]
#[ignore]
fn test_print_extracted_decls() {
    let Some(path) = env_path("MATHLIB_COMPAT_EXTRACT") else {
        println!("[SKIP] set MATHLIB_COMPAT_EXTRACT to a Lean 4 source file");
        return;
    };
    let content = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let decls = extract_decls(&content);
    for decl in &decls {
        println!("[{}] {}", decl.kind.keyword(), decl.text);
    }
    println!("{} declarations in {}", decls.len(), path.display());
}
