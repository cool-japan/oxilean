//! **Result tables** of the gates, in a form later phases reuse.
//!
//! * [`Table`]: one tab-separated row per file (or per list), appended and flushed as the pass
//!   goes, so that a cut-off loses at most a row.
//! * [`Gate`]: one summary per gate, `<name>.summary.json`: for every measured quantity the
//!   expected number, the measured number and whether they agree, the list of exceptions that
//!   was written before the pass (its file and length), the seconds of the pass, and free notes.
//! * [`write_list`]: an exception list, written **before** the measurement.

use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// A tab-separated table written row by row.
pub struct Table {
    path: PathBuf,
    out: std::io::BufWriter<std::fs::File>,
    /// Rows written.
    pub rows: usize,
}

impl Table {
    /// Creates `<dir>/<name>.tsv` with the given columns.
    pub fn create(dir: &Path, name: &str, columns: &[&str]) -> Table {
        let path = dir.join(format!("{name}.tsv"));
        let file =
            std::fs::File::create(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut table = Table {
            path,
            out: std::io::BufWriter::new(file),
            rows: 0,
        };
        table.line(&columns.join("\t"));
        table
    }

    fn line(&mut self, text: &str) {
        writeln!(self.out, "{text}")
            .and_then(|()| self.out.flush())
            .unwrap_or_else(|e| panic!("{}: {e}", self.path.display()));
    }

    /// Appends a row (tabs and newlines inside cells are replaced by spaces).
    pub fn row(&mut self, cells: &[String]) {
        let cells: Vec<String> = cells.iter().map(|c| c.replace(['\t', '\n'], " ")).collect();
        self.line(&cells.join("\t"));
        self.rows += 1;
    }

    /// The path of the table.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Writes an exception list (one entry per line) to `<dir>/<name>.list` and returns its path.
pub fn write_list(dir: &Path, name: &str, entries: &[String]) -> PathBuf {
    let path = dir.join(format!("{name}.list"));
    let mut text = entries.join("\n");
    text.push('\n');
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    path
}

/// One measured quantity of a gate.
#[derive(Clone, Debug)]
pub struct Check {
    /// What is counted.
    pub what: String,
    /// The expected number (`None`: reported only).
    pub expected: Option<u64>,
    /// The measured number.
    pub measured: u64,
    /// A reported count pinned by [`Gate::pin`] (W9 instrument, I4): a deterministic number the
    /// pass reports that must not move unnoticed.
    pub pin: bool,
}

/// The one name under which a planted fault's verdict ([`Gate::assert_caught`]) collects the
/// pinned reported counts ([`Gate::pin`]) it moves.
pub const PINS_MOVED: &str = "reported counts different from their pins";

/// The summary of one gate.
pub struct Gate {
    name: String,
    dir: PathBuf,
    started: Instant,
    checks: Vec<Check>,
    exceptions: Vec<Value>,
    notes: Vec<String>,
    samples: Vec<String>,
}

impl Gate {
    /// Starts the gate `name`, writing into `dir`.
    pub fn start(dir: &Path, name: &str) -> Gate {
        Gate {
            name: name.to_owned(),
            dir: dir.to_path_buf(),
            started: Instant::now(),
            checks: Vec::new(),
            exceptions: Vec::new(),
            notes: Vec::new(),
            samples: Vec::new(),
        }
    }

    /// Records a quantity that must equal `expected`.
    pub fn expect(&mut self, what: &str, expected: u64, measured: u64) {
        self.checks.push(Check {
            what: what.to_owned(),
            expected: Some(expected),
            measured,
            pin: false,
        });
    }

    /// Records a reported count that is deterministic and pinned (W9 instrument, I4): it fails
    /// the gate when it moves like an expectation, and a planted fault's verdict names every
    /// moved pin together as [`PINS_MOVED`].
    pub fn pin(&mut self, what: &str, pinned: u64, measured: u64) {
        self.checks.push(Check {
            what: what.to_owned(),
            expected: Some(pinned),
            measured,
            pin: true,
        });
    }

    /// Records a quantity that is reported only (timings and other numbers that are not
    /// deterministic; every deterministic one is pinned with [`Gate::pin`]).
    pub fn report(&mut self, what: &str, measured: u64) {
        self.checks.push(Check {
            what: what.to_owned(),
            expected: None,
            measured,
            pin: false,
        });
    }

    /// Names an exception list written before the pass.
    pub fn exceptions(&mut self, list: &Path, entries: usize, rule: &str) {
        self.exceptions.push(json!({
            "file": list.display().to_string(),
            "entries": entries,
            "rule": rule,
        }));
    }

    /// Adds a note.
    pub fn note(&mut self, text: impl Into<String>) {
        self.notes.push(text.into());
    }

    /// Adds a sample of a difference (at most 50 are kept).
    pub fn sample(&mut self, text: impl Into<String>) {
        if self.samples.len() < 50 {
            self.samples.push(text.into());
        }
    }

    /// The checks whose measured number differs from the expected one.
    pub fn failed(&self) -> Vec<&Check> {
        self.checks
            .iter()
            .filter(|c| c.expected.is_some_and(|e| e != c.measured))
            .collect()
    }

    /// **A planted fault's verdict** (W8 leftovers, L6): the checks that failed must be exactly
    /// `expected` (by their text, see [`Gate::expect`]; the moved pins of [`Gate::pin`] as the
    /// one name [`PINS_MOVED`]); every other expectation holds. Writes
    /// the failed checks to `<dir>/<name>.caught.txt`, then the summary ([`Gate::finish`]
    /// without its assertion), and panics with both lists when they differ. A fault test that
    /// passes is evidence that the fault broke what it should and nothing else, not merely
    /// that something failed.
    pub fn assert_caught(self, expected: &[&str]) -> Vec<String> {
        let mut failed: Vec<String> = self
            .failed()
            .iter()
            .map(|c| {
                if c.pin {
                    PINS_MOVED.to_owned()
                } else {
                    c.what.clone()
                }
            })
            .collect();
        failed.sort();
        failed.dedup();
        let lines: Vec<String> = self
            .failed()
            .iter()
            .map(|c| {
                format!(
                    "{}: expected {:?}, measured {}",
                    c.what, c.expected, c.measured
                )
            })
            .collect();
        let path = self.dir.join(format!("{}.caught.txt", self.name));
        std::fs::write(&path, lines.join("\n"))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        eprintln!("planted fault {}: {lines:#?}", self.name);
        let mut want: Vec<String> = expected.iter().map(|s| (*s).to_owned()).collect();
        want.sort();
        let name = self.name.clone();
        self.write_summary();
        assert!(!want.is_empty(), "a planted fault must name what it breaks");
        assert_eq!(
            failed, want,
            "planted fault {name}: the failed checks (left) are not the expected ones (right)"
        );
        failed
    }

    /// Writes the summary and prints the checks; the failed ones.
    fn write_summary(self) -> Vec<String> {
        let failed: Vec<String> = self
            .failed()
            .iter()
            .map(|c| {
                format!(
                    "{}: expected {:?}, measured {}",
                    c.what, c.expected, c.measured
                )
            })
            .collect();
        let checks: Vec<Value> = self
            .checks
            .iter()
            .map(|c| {
                json!({
                    "what": c.what,
                    "expected": c.expected,
                    "measured": c.measured,
                    "passed": c.expected.is_none_or(|e| e == c.measured),
                    "pin": c.pin,
                })
            })
            .collect();
        let summary = json!({
            "gate": self.name,
            "passed": failed.is_empty(),
            "seconds": self.started.elapsed().as_secs_f64(),
            "checks": checks,
            "exceptions": self.exceptions,
            "notes": self.notes,
            "samples": self.samples,
        });
        let path = self.dir.join(format!("{}.summary.json", self.name));
        let text = serde_json::to_string_pretty(&summary).expect("a summary serialises");
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        for c in &self.checks {
            eprintln!(
                "GATE {}\t{}\texpected {:?}\tmeasured {}",
                self.name, c.what, c.expected, c.measured
            );
        }
        eprintln!("GATE {} summary: {}", self.name, path.display());
        failed
    }

    /// Writes `<name>.summary.json` and fails the test when a check failed.
    pub fn finish(self) {
        let name = self.name.clone();
        let failed = self.write_summary();
        assert!(failed.is_empty(), "gate {name} failed: {failed:?}");
    }
}
