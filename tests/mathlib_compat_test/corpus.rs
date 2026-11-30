//! Whole-corpus scanning for the Mathlib4 parser-compatibility harness.
//!
//! [`scan_files`] runs extraction, normalization and parsing over a list of
//! `.lean` files on every available core. It returns the counts together with
//! every declaration that did not parse, so that a run can be written to a
//! file, compared with an earlier run and re-checked without walking the
//! corpus again.
//!
//! A declaration counts as parsed only when the parser accepts it **and**
//! reaches the end of the input. [`ParseOutcome::Trailing`] records the weaker
//! case, where a declaration was recognised but tokens were left over.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use oxilean_parse::{Lexer, Parser, TokenKind};

use super::assisted_env::assisted_env;
use super::extract::{extract_decls, DeclKind};
use super::normalize_heads::taken_apart;
use super::survival::SurvivalReport;

/// Stack size of one scanner thread.
///
/// The normalizer and the parser both recurse on nested terms, and the
/// default 2 MiB stack of a spawned thread leaves little margin for the
/// longest Mathlib declarations.
const SCAN_STACK_BYTES: usize = 32 * 1024 * 1024;

/// Number of characters of normalized text kept on each side of a failure
/// position in [`Failure::near`].
const NEAR_CHARS: usize = 48;

/// How one normalized declaration fared against the parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ParseOutcome {
    /// A declaration was parsed and the parser consumed the whole input.
    Ok,
    /// A declaration was parsed, but tokens were left over after it.
    Trailing {
        /// Character offset of the first leftover token.
        pos: usize,
        /// The first leftover token.
        token: String,
    },
    /// Lexing or parsing failed.
    Error {
        /// Character offset the error was reported at.
        pos: usize,
        /// The lexer or parser message, without its position prefix.
        message: String,
    },
}

/// Lex and parse `src` as one declaration, in the assisted environment
/// (core plus the Mathlib notations the normalizer's output relies on).
pub(super) fn parse_outcome(src: &str) -> ParseOutcome {
    let env = assisted_env();
    let tokens = Lexer::with_env(src, env).tokenize();
    for token in &tokens {
        if let TokenKind::Error(e) = &token.kind {
            return ParseOutcome::Error {
                pos: token.span.start,
                message: format!("lex error: {e}"),
            };
        }
    }
    let mut parser = Parser::with_env(tokens, env);
    match parser.parse_decl() {
        Ok(_) if parser.is_eof() => ParseOutcome::Ok,
        Ok(_) => {
            let token = parser.advance();
            ParseOutcome::Trailing {
                pos: token.span.start,
                token: format!("{}", token.kind),
            }
        }
        Err(e) => ParseOutcome::Error {
            pos: e.span.start,
            message: format!("{}", e.kind),
        },
    }
}

/// Counts for a set of files.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct CorpusStats {
    /// Files read.
    pub(super) files: usize,
    /// Declarations extracted.
    pub(super) total: usize,
    /// Declarations parsed with the whole input consumed.
    pub(super) ok: usize,
    /// Declarations parsed with tokens left over.
    pub(super) trailing: usize,
    /// Declarations the lexer or parser rejected, or the normalizer panicked on.
    pub(super) errors: usize,
}

impl CorpusStats {
    /// Add `other` to `self`.
    pub(super) fn add(&mut self, other: &CorpusStats) {
        self.files += other.files;
        self.total += other.total;
        self.ok += other.ok;
        self.trailing += other.trailing;
        self.errors += other.errors;
    }

    /// Declarations that did not parse to the end of the input.
    pub(super) fn failed(&self) -> usize {
        self.trailing + self.errors
    }

    /// Declarations for which `parse_decl` returned `Ok`, leftover tokens or
    /// not. This is the count the harness reported before the end-of-input
    /// check was added.
    pub(super) fn lenient_ok(&self) -> usize {
        self.ok + self.trailing
    }

    /// Percentage of declarations parsed to the end of the input.
    pub(super) fn rate(&self) -> f64 {
        percent(self.ok, self.total)
    }

    /// Percentage of declarations for which `parse_decl` returned `Ok`.
    pub(super) fn lenient_rate(&self) -> f64 {
        percent(self.lenient_ok(), self.total)
    }
}

/// `part` as a percentage of `whole`; `0.0` when `whole` is zero.
pub(super) fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}

/// One declaration that did not parse to the end of the input.
#[derive(Debug, Clone)]
pub(super) struct Failure {
    /// File the declaration came from, relative to the Mathlib4 checkout.
    pub(super) file: String,
    /// `true` when a declaration parsed but tokens were left over.
    pub(super) trailing: bool,
    /// Character offset into [`Failure::normalized`] where the problem was
    /// reported.
    pub(super) pos: usize,
    /// Parser message, or the first leftover token.
    pub(super) message: String,
    /// Normalized text around [`Failure::pos`], with `⟦⟧` marking the position.
    pub(super) near: String,
    /// The declaration as extracted from the Lean 4 source.
    pub(super) decl: String,
    /// The declaration after normalization.
    pub(super) normalized: String,
}

/// Result of scanning one file.
#[derive(Debug, Clone, Default)]
pub(super) struct FileReport {
    /// File name relative to the Mathlib4 checkout.
    pub(super) file: String,
    /// Counts for this file (`files` is 1).
    pub(super) stats: CorpusStats,
    /// Declarations of this file that did not parse to the end of the input.
    pub(super) failures: Vec<Failure>,
    /// `(declaration, normalized)` for the declarations that parsed. Filled
    /// only when the scan was asked to keep them; see [`scan_files_keeping_all`].
    pub(super) passed: Vec<(String, String)>,
    /// Counts per declaration keyword.
    pub(super) by_kind: BTreeMap<DeclKind, CorpusStats>,
    /// Operand-survival screen of the declarations that parsed; see
    /// [`super::survival`].
    pub(super) survival: SurvivalReport,
}

/// Message of the failure reported for a declaration whose parts the kind
/// adapter cannot tell apart; see [`taken_apart`].
const NOT_TAKEN_APART: &str = "the declaration could not be taken apart";

/// Normalize and parse one extracted declaration.
///
/// Returns the normalized text and the outcome. A declaration the kind
/// adapter cannot take apart fails without being parsed: its text is still
/// Lean 4, so a parse of it would say nothing. A panic inside the normalizer
/// or the parser is reported as an error for this declaration instead of
/// ending the run.
pub(super) fn check_decl(decl: &str) -> (String, ParseOutcome) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let text = decl.trim();
        match taken_apart(text) {
            Some(normalized) => {
                let outcome = parse_outcome(&normalized);
                (normalized, outcome)
            }
            None => (
                text.to_string(),
                ParseOutcome::Error {
                    pos: 0,
                    message: NOT_TAKEN_APART.to_string(),
                },
            ),
        }
    }));
    match result {
        Ok(pair) => pair,
        Err(payload) => {
            let what = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "non-string panic payload".to_string());
            (
                String::new(),
                ParseOutcome::Error {
                    pos: 0,
                    message: format!("panic: {what}"),
                },
            )
        }
    }
}

/// Text of `s` around character offset `pos`, with `⟦⟧` inserted at the
/// position.
///
/// The lexer works on a `Vec<char>`, so the offsets in its spans count
/// characters, not bytes.
pub(super) fn near(s: &str, pos: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    let pos = pos.min(chars.len());
    let from = pos.saturating_sub(NEAR_CHARS);
    let to = (pos + NEAR_CHARS).min(chars.len());
    let before: String = chars[from..pos].iter().collect();
    let after: String = chars[pos..to].iter().collect();
    format!("{before}\u{27E6}\u{27E7}{after}")
}

/// Assert that the Lean 4 declaration `decl` normalizes to text the parser
/// accepts to the end of the input.
///
/// Regression tests for individual normalizer fixes use this; the panic
/// message shows the normalized text with the failure position marked.
pub(super) fn assert_parses(decl: &str) {
    let (normalized, outcome) = check_decl(decl);
    match outcome {
        ParseOutcome::Ok => {}
        ParseOutcome::Trailing { pos, token } => panic!(
            "leftover token `{token}` after the declaration\n  lean: {decl}\n  near: {}",
            near(&normalized, pos)
        ),
        ParseOutcome::Error { pos, message } => panic!(
            "{message}\n  lean: {decl}\n  near: {}",
            near(&normalized, pos)
        ),
    }
}

/// Assert that the normalized text of `decl` is rejected by the lexer at the
/// character `ch`: a known assisted-mode regression of W6 (the normalizer
/// leaves `ch`, the rest of a Mathlib atom, where the lexer before W6 read
/// it as an identifier; Lean's identifier rule does not).
pub(super) fn assert_lex_error_at(decl: &str, ch: char) {
    let (normalized, outcome) = check_decl(decl);
    match outcome {
        ParseOutcome::Error { pos, message } if message.starts_with("lex error") => {
            assert_eq!(
                normalized.chars().nth(pos),
                Some(ch),
                "{message}\n  near: {}",
                near(&normalized, pos)
            );
        }
        other => panic!("expected a lex error at `{ch}`, got {other:?}\n  lean: {decl}"),
    }
}

/// [`assert_lex_error_at`] for a declaration whose normalizer rewrite has a
/// regression test of its own: the normalized text is rejected by the lexer
/// at `ch` (debris the normalizer leaves, which Lean's tokenizer rejects as
/// well), and it still holds every string of `kept` and none of `absent`, so
/// that the rewrite under test stays checked.
pub(super) fn assert_lex_error_normalizes(decl: &str, ch: char, kept: &[&str], absent: &[&str]) {
    assert_lex_error_at(decl, ch);
    let (normalized, _) = check_decl(decl);
    for part in kept {
        assert!(
            normalized.contains(part),
            "`{part}` is missing\n  lean: {decl}\n  norm: {normalized}"
        );
    }
    for part in absent {
        assert!(
            !normalized.contains(part),
            "`{part}` must not occur\n  lean: {decl}\n  norm: {normalized}"
        );
    }
}

/// Assert that `decl` parses to the end of the input and that its
/// normalized text holds every string of `kept` and none of `absent`.
///
/// The parser reads almost any sequence of terms as an application, so "it
/// parses" does not show that a rewrite kept its operands. A regression test
/// for a pass of the normalizer names what has to survive it.
pub(super) fn assert_normalizes(decl: &str, kept: &[&str], absent: &[&str]) {
    assert_parses(decl);
    let (normalized, _) = check_decl(decl);
    for part in kept {
        assert!(
            normalized.contains(part),
            "`{part}` is missing\n  lean: {decl}\n  norm: {normalized}"
        );
    }
    for part in absent {
        assert!(
            !normalized.contains(part),
            "`{part}` must not occur\n  lean: {decl}\n  norm: {normalized}"
        );
    }
}

/// Turn the result of [`check_decl`] into the normalized text (`Ok`, the
/// declaration parsed to the end) or a [`Failure`].
fn failure_from(
    file: &str,
    decl: &str,
    normalized: String,
    outcome: ParseOutcome,
) -> Result<String, Box<Failure>> {
    let (trailing, pos, message) = match outcome {
        ParseOutcome::Ok => return Ok(normalized),
        ParseOutcome::Trailing { pos, token } => (true, pos, format!("leftover token {token}")),
        ParseOutcome::Error { pos, message } => (false, pos, message),
    };
    Err(Box::new(Failure {
        file: file.to_string(),
        trailing,
        pos,
        message,
        near: near(&normalized, pos),
        decl: decl.to_string(),
        normalized,
    }))
}

/// Build the [`Failure`] for `decl`, or `None` when it parsed to the end.
pub(super) fn failure_of(file: &str, decl: &str) -> Option<Failure> {
    let (normalized, outcome) = check_decl(decl);
    failure_from(file, decl, normalized, outcome)
        .err()
        .map(|f| *f)
}

/// Name of `path` relative to `base`, with `/` separators.
fn relative_name(base: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(base).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Scan one file. Returns `None` when the file cannot be read as UTF-8.
///
/// With `keep_passed`, the declarations that parsed are kept in
/// [`FileReport::passed`] next to their normalized text.
fn scan_one(base: &Path, path: &Path, keep_passed: bool) -> Option<FileReport> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut report = FileReport {
        file: relative_name(base, path),
        ..FileReport::default()
    };
    report.stats.files = 1;
    for decl in extract_decls(&content) {
        let (normalized, outcome) = check_decl(&decl.text);
        let mut counted = CorpusStats {
            total: 1,
            ..CorpusStats::default()
        };
        match failure_from(&report.file, &decl.text, normalized, outcome) {
            Ok(normalized) => {
                counted.ok = 1;
                report.survival.record(&decl.text, &normalized);
                if keep_passed {
                    report.passed.push((decl.text, normalized));
                }
            }
            Err(f) => {
                if f.trailing {
                    counted.trailing = 1;
                } else {
                    counted.errors = 1;
                }
                report.failures.push(*f);
            }
        }
        report.stats.add(&counted);
        report.by_kind.entry(decl.kind).or_default().add(&counted);
    }
    Some(report)
}

/// All `.lean` files below `dir`, in sorted order.
pub(super) fn lean_files_recursive(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_lean_files(dir, &mut files);
    files.sort();
    files
}

fn collect_lean_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lean_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("lean") {
            out.push(path);
        }
    }
}

/// The `.lean` files directly inside `dir`, in sorted order.
pub(super) fn lean_files_flat(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("lean"))
        .collect();
    files.sort();
    files
}

/// Scan `files` on every available core.
///
/// File names in the reports are relative to `base`. The reports come back in
/// the order of `files`; unreadable files are left out.
pub(super) fn scan_files(base: &Path, files: &[PathBuf]) -> Vec<FileReport> {
    scan_files_impl(base, files, false)
}

/// Like [`scan_files`], and also keeps the declarations that parsed in
/// [`FileReport::passed`]. This holds the whole corpus in memory.
pub(super) fn scan_files_keeping_all(base: &Path, files: &[PathBuf]) -> Vec<FileReport> {
    scan_files_impl(base, files, true)
}

fn scan_files_impl(base: &Path, files: &[PathBuf], keep_passed: bool) -> Vec<FileReport> {
    if files.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(files.len());
    let mut slots: Vec<Option<FileReport>> = files.iter().map(|_| None).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                std::thread::Builder::new()
                    .name(format!("compat-scan-{worker}"))
                    .stack_size(SCAN_STACK_BYTES)
                    .spawn_scoped(scope, move || {
                        files
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| i % workers == worker)
                            .map(|(i, path)| (i, scan_one(base, path, keep_passed)))
                            .collect::<Vec<_>>()
                    })
                    .expect("spawning a scanner thread")
            })
            .collect();
        for handle in handles {
            let done = handle.join().expect("a scanner thread panicked");
            for (i, report) in done {
                slots[i] = report;
            }
        }
    });
    slots.into_iter().flatten().collect()
}

/// Sum of the counts in `reports`.
pub(super) fn total_stats(reports: &[FileReport]) -> CorpusStats {
    let mut stats = CorpusStats::default();
    for report in reports {
        stats.add(&report.stats);
    }
    stats
}

/// Counts per declaration keyword over `reports`, for the kinds the harness
/// checks.
pub(super) fn kind_stats(reports: &[FileReport]) -> BTreeMap<DeclKind, CorpusStats> {
    let mut kinds: BTreeMap<DeclKind, CorpusStats> = BTreeMap::new();
    for report in reports {
        for (kind, stats) in &report.by_kind {
            kinds.entry(*kind).or_default().add(stats);
        }
    }
    kinds
}

/// Escape tabs, line breaks and backslashes so `s` fits in one TSV field.
pub(super) fn escape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// Inverse of [`escape_field`].
fn unescape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// Header line of a failure dump.
const DUMP_HEADER: &str = "kind\tfile\tpos\tmessage\tnear\tdecl\tnormalized";

/// Render every failure in `reports` as tab-separated lines, one per
/// declaration, under [`DUMP_HEADER`].
pub(super) fn failures_tsv(reports: &[FileReport]) -> String {
    let mut out = String::from(DUMP_HEADER);
    out.push('\n');
    for failure in reports.iter().flat_map(|r| r.failures.iter()) {
        let kind = if failure.trailing {
            "trailing"
        } else {
            "error"
        };
        // Writing to a String cannot fail.
        let _ = writeln!(
            out,
            "{kind}\t{}\t{}\t{}\t{}\t{}\t{}",
            escape_field(&failure.file),
            failure.pos,
            escape_field(&failure.message),
            escape_field(&failure.near),
            escape_field(&failure.decl),
            escape_field(&failure.normalized),
        );
    }
    out
}

/// Render every declaration in `reports`, parsed or not, as tab-separated
/// lines `kind`, `file`, `decl`, `normalized`, where `kind` is `ok`,
/// `trailing` or `error`. The reports must come from
/// [`scan_files_keeping_all`].
pub(super) fn all_decls_tsv(reports: &[FileReport]) -> String {
    let mut out = String::from("kind\tfile\tdecl\tnormalized\n");
    for report in reports {
        for (decl, normalized) in &report.passed {
            let _ = writeln!(
                out,
                "ok\t{}\t{}\t{}",
                escape_field(&report.file),
                escape_field(decl),
                escape_field(normalized),
            );
        }
        for failure in &report.failures {
            let kind = if failure.trailing {
                "trailing"
            } else {
                "error"
            };
            let _ = writeln!(
                out,
                "{kind}\t{}\t{}\t{}",
                escape_field(&failure.file),
                escape_field(&failure.decl),
                escape_field(&failure.normalized),
            );
        }
    }
    out
}

/// Read the `(file, declaration)` pairs back from a dump written by
/// [`failures_tsv`].
pub(super) fn read_dumped_decls(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|line| !line.is_empty() && *line != DUMP_HEADER)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                [_, file, _, _, _, decl, ..] => Some((unescape_field(file), unescape_field(decl))),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_distinguishes_leftover_tokens() {
        assert_eq!(
            parse_outcome("theorem t : forall (n : Nat), n = n := sorry"),
            ParseOutcome::Ok
        );
        assert!(matches!(
            parse_outcome("axiom a : Nat )"),
            ParseOutcome::Trailing { .. }
        ));
        assert!(matches!(
            parse_outcome("theorem t : := sorry"),
            ParseOutcome::Error { .. }
        ));
    }

    #[test]
    fn dump_round_trips_declarations() {
        let decl = "theorem t (x : \u{2115}) :\tx = x := by\n  rfl \\ done";
        let failure = Failure {
            file: "Mathlib/A/B.lean".to_string(),
            trailing: false,
            pos: 3,
            message: "unexpected token".to_string(),
            near: "the\u{27E6}\u{27E7}orem".to_string(),
            decl: decl.to_string(),
            normalized: "theorem t".to_string(),
        };
        let report = FileReport {
            file: failure.file.clone(),
            failures: vec![failure],
            ..FileReport::default()
        };
        let text = failures_tsv(&[report]);
        assert_eq!(text.lines().count(), 2, "header plus one failure: {text}");
        assert_eq!(
            read_dumped_decls(&text),
            vec![("Mathlib/A/B.lean".to_string(), decl.to_string())]
        );
    }

    #[test]
    fn near_counts_characters_not_bytes() {
        let s = "a \u{2115} b";
        // Character 3 is the space after the three-byte `ℕ`.
        assert_eq!(near(s, 3), "a \u{2115}\u{27E6}\u{27E7} b");
        assert_eq!(near(s, 999), "a \u{2115} b\u{27E6}\u{27E7}");
    }

    #[test]
    fn rates_are_zero_for_an_empty_corpus() {
        let stats = CorpusStats::default();
        assert_eq!(stats.rate(), 0.0);
        assert_eq!(stats.lenient_rate(), 0.0);
    }
}
