//! **One directory per author step, and the one entry point of a family's replay test**
//! (orchestrator's decision for W10 step 0, refining N5.2 points 1 and 3).
//!
//! A family's fixtures are `tests/fixtures/native/<family>/<author step>/`: the author's
//! `cases.tsv`, `branches.tsv`, `antiquots.tsv` verbatim (gate G-BR compares them byte for byte
//! with the author's directory), the generated `cases.lean`, the recorded `cases.out` of a
//! toolchain family, and the porter's own `cases-port.tsv` (its cases go into the same
//! program). The answers of a Mathlib family live outside the repository under
//! `<root>/<family>/<author step>/cases.out` ([`Answers::Under`]).
//!
//! [`family_report`] is what `tests/native_<family>.rs` calls: for every step directory of the
//! family, in name order, it reads the cases, checks `program_is_current`, runs the label check
//! ([`super::authors::check_labels`]), then the replay and its summary; once per family it runs
//! the antiquotation check ([`super::authors::check_antiquots`]) over the union of the step
//! directories' `antiquots.tsv`. Nothing panics inside: the test asserts on the
//! [`FamilyReport`] (counts per directory: cases, identical, different, gaps by name and part,
//! skipped by reason, cases without a port by constant, exempt labels; and every failure as a
//! message, [`FamilyReport::failures`]).
//!
//! # The Mathlib route (S0c2; decision N5.2 point 3)
//!
//! The answers of a Mathlib family (`crossref`, `script`: [`super::lean::is_mathlib_family`])
//! are not in the repository. [`answers_of`] reads the variable `OXILEAN_NATIVE_ORACLES`
//! ([`ENV_NATIVE_ORACLES`]): set, the answers are `<root>/<family>/<author step>/cases.out`;
//! not set, every case of the family is skipped with the named message
//! [`SKIP_NO_NATIVE_ORACLES`] and counted under it ([`Summary::skipped`]). A toolchain family's
//! answers are beside its cases whatever the variable says. A case with the flag
//! `grammar=mathlib` needs the grammar dump besides (`OXILEAN_GRAMMAR_ROOT`); without it the
//! case is skipped with [`super::oracle::SKIP_NO_GRAMMAR_ROOT`], counted the same way.
//!
//! # Regeneration
//!
//! [`regenerate_family`] runs real Lean on every stored program and compares what it prints
//! with the stored answers (the `R` lines in order, the `T` line, the other lines as a sorted
//! list): through `OXILEAN_LEAN_BIN` for a toolchain family, through `OXILEAN_MATHLIB_LEAN`
//! ([`ENV_MATHLIB_LEAN`]: a wrapper that runs `lean` with the `LEAN_PATH` of a Mathlib checkout
//! at the pinned commit and its built modules) for a Mathlib family. Without the variable
//! nothing runs and the result is the named skip ([`SKIP_NO_LEAN_BIN`],
//! [`SKIP_NO_MATHLIB_LEAN`]); the replay still runs on the stored answers.

use super::authors::{
    check_antiquots, check_labels, parse_antiquots, parse_branches, read_optional, AntiquotReport,
    LabelReport, ANTIQUOTS_FILE, BRANCHES_FILE,
};
use super::cases::{read_dir, CASES_FILE, OUT_FILE, PROGRAM_FILE};
use super::lean::{check_current, is_mathlib_family};
use super::oracle::{parse_answers, replay, stderr_agrees, summarize, Summary};
use oxilean_syntax::native::registry::FAMILIES;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The variable that names the corpus-side directory of the Mathlib families' answers
/// (`<root>/<family>/<author step>/cases.out`).
pub const ENV_NATIVE_ORACLES: &str = "OXILEAN_NATIVE_ORACLES";

/// The variable that names real Lean for the programs of the Mathlib families: a wrapper that
/// runs `lean` with the `LEAN_PATH` of a Mathlib checkout at the pinned commit and its built
/// `.olean` files.
pub const ENV_MATHLIB_LEAN: &str = "OXILEAN_MATHLIB_LEAN";

/// The message of every case of a Mathlib family without `OXILEAN_NATIVE_ORACLES`.
pub const SKIP_NO_NATIVE_ORACLES: &str =
    "skipped: OXILEAN_NATIVE_ORACLES is not set (Mathlib-native oracles are corpus side)";

/// The message of the regeneration of a toolchain family without `OXILEAN_LEAN_BIN`.
pub const SKIP_NO_LEAN_BIN: &str =
    "skipped: OXILEAN_LEAN_BIN is not set (regenerating the answers needs real Lean)";

/// The message of the regeneration of a Mathlib family without `OXILEAN_MATHLIB_LEAN`.
pub const SKIP_NO_MATHLIB_LEAN: &str = "skipped: OXILEAN_MATHLIB_LEAN is not set (regenerating \
     a Mathlib family's answers needs real Lean with Mathlib's built modules)";

/// Where the answers (`cases.out`) of a family's step directories are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answers {
    /// Beside the case files (toolchain families: in the repository).
    Beside,
    /// Under `<root>/<family>/<step>/` (Mathlib families: the corpus side; the caller reads the
    /// root from its variable).
    Under(PathBuf),
    /// Not available: every case is skipped with this reason (the caller's named message, for
    /// example a Mathlib family without its variable).
    Skip(String),
}

/// Where the answers of `family` are, given the value of `OXILEAN_NATIVE_ORACLES`: beside the
/// cases for a toolchain family; for a Mathlib family under that root, or the named skip
/// [`SKIP_NO_NATIVE_ORACLES`] without it.
pub fn answers_for(family: &str, oracles_root: Option<&OsStr>) -> Answers {
    if !is_mathlib_family(family) {
        return Answers::Beside;
    }
    match oracles_root {
        Some(root) => Answers::Under(PathBuf::from(root)),
        None => Answers::Skip(SKIP_NO_NATIVE_ORACLES.to_owned()),
    }
}

/// [`answers_for`] with the process's `OXILEAN_NATIVE_ORACLES`: what a family test passes to
/// [`family_report`].
pub fn answers_of(family: &str) -> Answers {
    answers_for(family, std::env::var_os(ENV_NATIVE_ORACLES).as_deref())
}

/// The variable that names real Lean for the programs of `family`.
pub fn lean_variable(family: &str) -> &'static str {
    if is_mathlib_family(family) {
        ENV_MATHLIB_LEAN
    } else {
        crate::common::ENV_LEAN_BIN
    }
}

/// What regenerating the answers of one step directory gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Regenerated {
    /// Not run, with the named reason (no Lean named, or no stored answers to compare with).
    Skipped(String),
    /// Real Lean's output is the stored one: the numbers of `R` lines and of other lines.
    Same {
        /// `R` lines compared, in order.
        r_lines: usize,
        /// Other lines (the `T` line, standard error, traces) compared as a sorted list.
        other_lines: usize,
    },
    /// Real Lean could not be run, failed, or printed something else.
    Differs(String),
}

/// An output split for the comparison: the `R` lines in order, every other line sorted (Lean
/// writes panics and traces to either stream, so their order is not fixed).
fn split_output(text: &str) -> (Vec<&str>, Vec<&str>) {
    let (r, mut other): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.starts_with("R\t"));
    other.sort_unstable();
    (r, other)
}

/// Runs real Lean (`lean`, a program or wrapper taking the file as its argument) on the stored
/// program of the step directory `dir` of `family` and compares its output (standard output,
/// then standard error; `LEAN_BACKTRACE=0`) with the stored answers. `lean` is the value of
/// [`lean_variable`]`(family)`; `None` gives the named skip.
pub fn regenerate(
    family: &str,
    dir: &Path,
    answers: &Answers,
    lean: Option<&OsStr>,
) -> Regenerated {
    let Some(lean) = lean else {
        return Regenerated::Skipped(
            if is_mathlib_family(family) {
                SKIP_NO_MATHLIB_LEAN
            } else {
                SKIP_NO_LEAN_BIN
            }
            .to_owned(),
        );
    };
    let step = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let out_path = match answers {
        Answers::Beside => dir.join(OUT_FILE),
        Answers::Under(root) => root.join(family).join(step).join(OUT_FILE),
        Answers::Skip(reason) => return Regenerated::Skipped(reason.clone()),
    };
    let stored = match std::fs::read_to_string(&out_path) {
        Ok(text) => text,
        Err(e) => return Regenerated::Differs(format!("{}: {e}", out_path.display())),
    };
    let output = match std::process::Command::new(lean)
        .arg(PROGRAM_FILE)
        .env("LEAN_BACKTRACE", "0")
        .current_dir(dir)
        .output()
    {
        Ok(output) => output,
        Err(e) => return Regenerated::Differs(format!("{}: {e}", lean.to_string_lossy())),
    };
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    if output.status.code() != Some(0) {
        return Regenerated::Differs(format!(
            "{}: Lean exited with {:?}:\n{text}",
            dir.display(),
            output.status.code()
        ));
    }
    let (ours, theirs) = (split_output(&text), split_output(&stored));
    if ours == theirs {
        return Regenerated::Same {
            r_lines: ours.0.len(),
            other_lines: ours.1.len(),
        };
    }
    let first = ours
        .0
        .iter()
        .zip(theirs.0.iter())
        .find(|(a, b)| a != b)
        .map(|(a, _)| a.split('\t').nth(1).unwrap_or_default().to_owned());
    Regenerated::Differs(format!(
        "{}: Lean's output differs from {} ({} / {} R lines, {} / {} other lines; first \
         different R line: {first:?})",
        dir.display(),
        out_path.display(),
        ours.0.len(),
        theirs.0.len(),
        ours.1.len(),
        theirs.1.len()
    ))
}

/// [`regenerate`] for every step directory of `family_dir`, in name order: (step, result).
pub fn regenerate_family(
    family_dir: &Path,
    answers: &Answers,
    lean: Option<&OsStr>,
) -> Result<Vec<(String, Regenerated)>, String> {
    let family = family_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    Ok(step_dirs(family_dir)?
        .iter()
        .map(|dir| {
            let step = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_owned();
            (step, regenerate(family, dir, answers, lean))
        })
        .collect())
}

/// The step directories of a family directory: its subdirectories with a `cases.tsv`, in name
/// order. A `cases.tsv` directly in the family directory is an error (the layout has one
/// directory per author step).
pub fn step_dirs(family_dir: &Path) -> Result<Vec<PathBuf>, String> {
    if family_dir.join(CASES_FILE).exists() {
        return Err(format!(
            "{}: a {CASES_FILE} directly in the family directory; cases live in one directory \
             per author step (<family>/<step>/{CASES_FILE})",
            family_dir.display()
        ));
    }
    let entries =
        std::fs::read_dir(family_dir).map_err(|e| format!("{}: {e}", family_dir.display()))?;
    let mut dirs = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| format!("{}: {e}", family_dir.display()))?
            .path();
        if path.is_dir() && path.join(CASES_FILE).exists() {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs)
}

/// The report of one step directory.
#[derive(Clone, Debug, Default)]
pub struct StepReport {
    /// The directory's name (the author step).
    pub step: String,
    /// Cases (author's and porter's).
    pub cases: usize,
    /// `program_is_current`: `Some` with the generator's message when the stored program is not
    /// the generator's output.
    pub program: Option<String>,
    /// The label check.
    pub labels: LabelReport,
    /// The replay's counts ([`Summary`]); empty when the cases or the answers could not be read.
    pub summary: Summary,
    /// The other output lines (standard error, traces) against the engine's: the number of lines
    /// compared, or the difference; `None` when the replay did not run.
    pub stderr: Option<Result<usize, String>>,
    /// Errors reading the directory's files (cases, branch list, answers).
    pub errors: Vec<String>,
}

impl StepReport {
    /// Gaps counted by (native, part).
    pub fn gap_counts(&self) -> BTreeMap<(String, Option<String>), usize> {
        let mut out = BTreeMap::new();
        for gap in self.summary.gaps.values() {
            *out.entry(gap.clone()).or_default() += 1;
        }
        out
    }
}

/// The report of a family.
#[derive(Clone, Debug, Default)]
pub struct FamilyReport {
    /// The family.
    pub family: String,
    /// One report per step directory, in name order.
    pub steps: Vec<StepReport>,
    /// The antiquotation check over the union of the steps' `antiquots.tsv`.
    pub antiquots: AntiquotReport,
    /// Errors of the family as a whole (no such family, no step directory, an unreadable
    /// `antiquots.tsv`).
    pub errors: Vec<String>,
}

impl FamilyReport {
    /// The step report of `step`.
    pub fn step(&self, step: &str) -> Option<&StepReport> {
        self.steps.iter().find(|s| s.step == step)
    }

    /// Every failure of the report that no count can hold: unreadable files, a stale program,
    /// label errors, different and broken cases, a difference of the other output lines,
    /// antiquotation errors. Gaps, skips, cases without a port and exempt labels are counts the
    /// family test pins itself.
    pub fn failures(&self) -> Vec<String> {
        let mut out: Vec<String> = self.errors.clone();
        for s in &self.steps {
            let at = |m: &str| format!("{}/{}: {m}", self.family, s.step);
            out.extend(s.errors.iter().map(|e| at(e)));
            if let Some(e) = &s.program {
                out.push(at(e));
            }
            out.extend(s.labels.errors.iter().map(|e| at(e)));
            out.extend(
                s.summary
                    .different
                    .iter()
                    .map(|e| at(&format!("different: {e}"))),
            );
            out.extend(s.summary.broken.iter().map(|e| at(&format!("broken: {e}"))));
            if let Some(Err(e)) = &s.stderr {
                out.push(at(e));
            }
        }
        out.extend(
            self.antiquots
                .errors
                .iter()
                .map(|e| format!("{}: {e}", self.family)),
        );
        out
    }
}

/// The report of one step directory of `family`.
pub fn step_report(family: &str, dir: &Path, answers: &Answers) -> StepReport {
    let step = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned();
    let mut report = StepReport {
        step: step.clone(),
        program: check_current(dir).err(),
        ..StepReport::default()
    };
    let cases = match read_dir(dir) {
        Ok(cases) => cases,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    report.cases = cases.len();
    match read_optional(dir, BRANCHES_FILE) {
        Ok(Some(text)) => match parse_branches(BRANCHES_FILE, &text) {
            Ok(branches) => report.labels = check_labels(&branches, &cases),
            Err(e) => report.errors.push(e),
        },
        Ok(None) => report
            .errors
            .push(format!("no {BRANCHES_FILE} (every author step writes one)")),
        Err(e) => report.errors.push(e),
    }
    let out_path = match answers {
        Answers::Beside => dir.join(OUT_FILE),
        Answers::Under(root) => root.join(family).join(&step).join(OUT_FILE),
        Answers::Skip(reason) => {
            report.summary.skipped.insert(reason.clone(), cases.len());
            return report;
        }
    };
    let parsed = std::fs::read_to_string(&out_path)
        .map_err(|e| format!("{}: {e}", out_path.display()))
        .and_then(|text| parse_answers(&text));
    let lean = match parsed {
        Ok(lean) => lean,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    match replay(&cases, &lean, None) {
        Ok(results) => report.summary = summarize(&results),
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    }
    report.stderr = Some(stderr_agrees(&cases, &lean, None));
    report
}

/// **The entry point of a family's replay test**: every step directory of `family_dir` (whose
/// name is the family), then the antiquotation check over their union.
pub fn family_report(family_dir: &Path, answers: &Answers) -> FamilyReport {
    let family = family_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned();
    let mut report = FamilyReport {
        family: family.clone(),
        ..FamilyReport::default()
    };
    if !FAMILIES.iter().any(|f| f.name == family) {
        report.errors.push(format!(
            "{}: the directory is not named after a native family",
            family_dir.display()
        ));
        return report;
    }
    let dirs = match step_dirs(family_dir) {
        Ok(dirs) => dirs,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    if dirs.is_empty() {
        report.errors.push(format!(
            "{}: no step directory with a {CASES_FILE}",
            family_dir.display()
        ));
    }
    let mut rows = Vec::new();
    for dir in &dirs {
        report.steps.push(step_report(&family, dir, answers));
        match read_optional(dir, ANTIQUOTS_FILE) {
            Ok(Some(text)) => match parse_antiquots(ANTIQUOTS_FILE, &text) {
                Ok(r) => rows.extend(r),
                Err(e) => report.errors.push(format!("{}: {e}", dir.display())),
            },
            Ok(None) => report.errors.push(format!(
                "{}: no {ANTIQUOTS_FILE} (every author step writes one, empty when the step's \
                 natives build no antiquotation)",
                dir.display()
            )),
            Err(e) => report.errors.push(e),
        }
    }
    report.antiquots = check_antiquots(&family, &rows);
    report
}
