//! Test infrastructure: parsing helpers, directory scanning, stats reporting.

use std::path::{Path, PathBuf};

use super::corpus::{
    lean_files_flat, lean_files_recursive, parse_outcome, scan_files, FileReport, ParseOutcome,
};
use super::types::CompatStats;

/// Failures a directory run keeps as samples.
const SAMPLE_FAILURES: usize = 5;

/// Characters of a declaration shown in a sample failure.
const SNIPPET_CHARS: usize = 80;

/// Whether `src` (already normalized) is one declaration the parser accepts
/// to the end of the input.
pub(super) fn try_parse_decl(src: &str) -> bool {
    parse_outcome(src) == ParseOutcome::Ok
}

/// Like [`try_parse_decl`], with the reason on failure.
pub(super) fn try_parse_decl_err(src: &str) -> Result<(), String> {
    match parse_outcome(src) {
        ParseOutcome::Ok => Ok(()),
        ParseOutcome::Trailing { token, .. } => {
            Err(format!("leftover token after the declaration: {token}"))
        }
        ParseOutcome::Error { message, .. } => Err(message),
    }
}

/// Run the compatibility check on the `.lean` files directly in `dir`.
pub(super) fn run_compat_on_dir(dir: &Path, max_files: usize) -> CompatStats {
    run_compat_on_files(dir, lean_files_flat(dir), max_files)
}

/// Run the compatibility check on the `.lean` files in `dir` and below.
pub(super) fn run_compat_recursive(dir: &Path, max_files: usize) -> CompatStats {
    run_compat_on_files(dir, lean_files_recursive(dir), max_files)
}

/// Check the first `max_files` of `files` (they are in sorted order).
fn run_compat_on_files(dir: &Path, mut files: Vec<PathBuf>, max_files: usize) -> CompatStats {
    files.truncate(max_files);
    let reports = scan_files(dir, &files);
    let mut stats = CompatStats::default();
    for report in &reports {
        stats.files_processed += 1;
        stats.total += report.stats.total;
        stats.parsed_ok += report.stats.ok;
    }
    stats.failures = sample_failures(&reports);
    stats
}

/// The first few failures of `reports` as `(declaration snippet, reason)`.
fn sample_failures(reports: &[FileReport]) -> Vec<(String, String)> {
    reports
        .iter()
        .flat_map(|r| r.failures.iter())
        .take(SAMPLE_FAILURES)
        .map(|f| {
            let mut snippet: String = f.decl.chars().take(SNIPPET_CHARS).collect();
            if f.decl.chars().count() > SNIPPET_CHARS {
                snippet.push_str("...");
            }
            (snippet, f.message.clone())
        })
        .collect()
}

/// Mathlib4 root directory. Set via `MATHLIB4_ROOT` env var or `.env.mathlib` file.
pub(super) fn mathlib4_root() -> Option<String> {
    if let Ok(val) = std::env::var("MATHLIB4_ROOT") {
        if !val.is_empty() {
            return Some(val);
        }
    }
    let env_file = Path::new(env!("CARGO_MANIFEST_DIR")).join(".env.mathlib");
    if let Ok(content) = std::fs::read_to_string(&env_file) {
        for line in content.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            if let Some(val) = line.strip_prefix("MATHLIB4_ROOT=") {
                let val = val.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}
/// Print a compat stats report.
pub(super) fn print_stats(category: &str, stats: &CompatStats) {
    println!(
        "\n[CompatStats] Category: {category}\n\
         Files processed: {}\n\
         Total declarations: {}\n\
         Parsed OK: {} ({:.1}%)",
        stats.files_processed,
        stats.total,
        stats.parsed_ok,
        stats.success_rate()
    );
    if !stats.failures.is_empty() {
        println!("  Sample failures:");
        for (snippet, reason) in &stats.failures {
            println!("    [{reason}] {snippet}");
        }
    }
}
