//! Per-directory Mathlib4 compatibility, taken from the directory tree on disk.
//!
//! One scan reads every `.lean` file under `Mathlib/` and the `Archive/` and
//! `Counterexamples/` trees next to it (no sampling, no file limit) and adds
//! the per-file figures up per directory, twice: the files directly inside a
//! directory, and the whole subtree below it. A directory is named by its
//! path relative to the checkout root (`Mathlib/Algebra/Group`,
//! `Archive/Imo`).
//!
//! Nothing here lists a directory by name. A directory added to Mathlib is
//! measured by the next run, and the tests below also fail when the scan
//! leaves a file out, so the coverage cannot rot silently the way a
//! hand-written list did.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::corpus::{lean_files_recursive, percent, scan_files, CorpusStats, FileReport};
use super::test_infra::mathlib4_root;

/// Lowest subtree parse rate, in percent, a top-level group must reach.
///
/// A group is a directory directly under `Mathlib/`, the files directly in
/// `Mathlib/`, `Archive/` or `Counterexamples/`. Measured on the latest
/// Mathlib4: the lowest group holding declarations is `Mathlib/Computability`
/// at 99.752 % (1606/1610); the constant sits just under that. It is to be
/// raised when the figures improve.
const MIN_GROUP_RATE: f64 = 99.5;

/// Lowest subtree parse rate, in percent, a directory with at least
/// [`MIN_DIR_DECLS`] declarations must reach.
///
/// Measured on the latest Mathlib4: the lowest directory of that size is
/// `Mathlib/CategoryTheory/Bicategory/Span` at 97.101 %; the constant sits
/// just under it. It is to be raised when the figures improve.
const MIN_DIR_RATE: f64 = 96.5;

/// Fewest declarations in a subtree for [`MIN_DIR_RATE`] to apply.
///
/// A directory with five declarations cannot be held to a percentage: one
/// failure is 20 %. Smaller directories are still counted and listed. Chosen
/// so that one failure moves the rate by at most 2 points.
const MIN_DIR_DECLS: usize = 50;

/// Number of directories listed as the lowest.
const LOWEST_LISTED: usize = 30;

/// Top-level groups of the checkout that sit next to `Mathlib/` and are
/// scanned whole.
const EXTRA_ROOTS: [&str; 2] = ["Archive", "Counterexamples"];

/// Figures of one directory.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct DirFigures {
    /// The `.lean` files directly inside the directory.
    direct: CorpusStats,
    /// The directory and everything below it.
    subtree: CorpusStats,
}

/// Parse figures per directory, built from per-file reports.
#[derive(Debug, Default)]
struct DirTable {
    dirs: BTreeMap<String, DirFigures>,
}

/// The directory part of a `/`-separated file path; `None` for a bare file name.
fn parent_dir(file: &str) -> Option<&str> {
    file.rfind('/').map(|i| &file[..i])
}

impl DirTable {
    /// Add every report to its own directory (`direct`) and to each of its
    /// ancestors (`subtree`). A report's `file` is a `/`-separated path
    /// relative to the checkout root; a file with no directory is ignored.
    fn from_reports(reports: &[FileReport]) -> Self {
        let mut table = DirTable::default();
        for report in reports {
            let Some(dir) = parent_dir(&report.file) else {
                continue;
            };
            table
                .dirs
                .entry(dir.to_string())
                .or_default()
                .direct
                .add(&report.stats);
            let mut ancestor = Some(dir);
            while let Some(name) = ancestor {
                table
                    .dirs
                    .entry(name.to_string())
                    .or_default()
                    .subtree
                    .add(&report.stats);
                ancestor = parent_dir(name);
            }
        }
        table
    }

    /// Figures of `dir`; all zero when no scanned file lies in it.
    fn figures(&self, dir: &str) -> DirFigures {
        self.dirs.get(dir).copied().unwrap_or_default()
    }

    /// Directories whose subtree holds at least one declaration.
    fn with_declarations(&self) -> Vec<(&str, &CorpusStats)> {
        self.dirs
            .iter()
            .filter(|(_, f)| f.subtree.total > 0)
            .map(|(name, f)| (name.as_str(), &f.subtree))
            .collect()
    }

    /// How many directories hold declarations, and how many of those parse
    /// completely.
    fn counts(&self) -> (usize, usize) {
        let held = self.with_declarations();
        let full = held.iter().filter(|(_, s)| s.ok == s.total).count();
        (held.len(), full)
    }

    /// The `n` directories with the lowest subtree rate among those holding
    /// declarations. Ties go to the larger subtree, then to the name.
    fn lowest(&self, n: usize) -> Vec<(&str, &CorpusStats)> {
        let mut held = self.with_declarations();
        held.sort_by(|a, b| {
            a.1.rate()
                .total_cmp(&b.1.rate())
                .then(b.1.total.cmp(&a.1.total))
                .then(a.0.cmp(b.0))
        });
        held.truncate(n);
        held
    }

    /// Directories with at least `min_decls` declarations whose subtree rate
    /// is below `min_rate`, in name order.
    fn under_minimum(&self, min_rate: f64, min_decls: usize) -> Vec<(&str, &CorpusStats)> {
        self.with_declarations()
            .into_iter()
            .filter(|(_, s)| s.total >= min_decls && s.rate() < min_rate)
            .collect()
    }

    /// The top-level groups: for each name of `top_dirs` (found on disk) its
    /// subtree, and the files directly in `root_name` as one more group when
    /// there are any. A directory with no scanned file shows up with zero
    /// files, so that a test can name it.
    fn groups(&self, root_name: &str, top_dirs: &[String]) -> Vec<(String, CorpusStats)> {
        let mut groups: Vec<(String, CorpusStats)> = top_dirs
            .iter()
            .map(|name| (name.clone(), self.figures(name).subtree))
            .collect();
        let loose = self.figures(root_name).direct;
        if loose.files > 0 {
            groups.push((format!("{root_name}/*.lean"), loose));
        }
        groups
    }
}

/// One line of figures: files, declarations, parsed, rate.
fn figures_line(stats: &CorpusStats) -> String {
    format!(
        "{:>6} files {:>8} decls {:>8} parsed {:>8.3}%",
        stats.files,
        stats.total,
        stats.ok,
        stats.rate()
    )
}

/// The Markdown table of the top-level groups, then one line with the number
/// of directories that hold declarations and how many are at 100 %.
fn groups_markdown(groups: &[(String, CorpusStats)], held: usize, full: usize) -> String {
    let mut out = String::from(
        "| Group | Files | Declarations | Parsed | Rate |\n|---|---:|---:|---:|---:|\n",
    );
    let mut total = CorpusStats::default();
    for (name, stats) in groups {
        let rate = if stats.total == 0 {
            "n/a".to_string()
        } else {
            format!("{:.3} %", stats.rate())
        };
        out.push_str(&format!(
            "| `{name}` | {} | {} | {} | {rate} |\n",
            stats.files, stats.total, stats.ok
        ));
        total.add(stats);
    }
    out.push_str(&format!(
        "| **Total** | {} | {} | {} | {:.3} % |\n\n",
        total.files,
        total.total,
        total.ok,
        total.rate()
    ));
    out.push_str(&format!(
        "{held} directories hold declarations, {full} of them at 100 % ({:.1} %).\n",
        percent(full, held)
    ));
    out
}

/// What one scan of a checkout found.
struct CorpusScan {
    /// Name of the Mathlib root directory (`Mathlib`).
    root_name: String,
    /// Top-level group directories found on disk, as `Mathlib/<dir>`,
    /// `Archive`, `Counterexamples`.
    top_dirs: Vec<String>,
    /// `.lean` files found on disk under the roots by [`lean_files_on_disk`],
    /// a walk independent of the one that builds the scan list.
    files_on_disk: Vec<String>,
    /// Files the scan reported.
    files_scanned: Vec<String>,
    /// Figures per directory.
    table: DirTable,
}

/// The directories directly inside `dir`, sorted.
fn subdirectories(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

/// The regular `.lean` files below `dir`, as `/`-separated paths relative to
/// `base`, sorted.
///
/// This walk shares nothing with [`lean_files_recursive`], so that a file
/// the scan list leaves out shows up as a difference. It does not follow
/// symbolic links: a linked directory or file would be counted by the scan
/// list and not here, and the coverage test names it.
fn lean_files_on_disk(base: &Path, dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|e| e == "lean") {
                let rel = path.strip_prefix(base).unwrap_or(&path);
                let parts: Vec<String> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                out.push(parts.join("/"));
            }
        }
    }
    out.sort();
    out
}

/// Names listed in a failure message, at most.
const NAMES_LISTED: usize = 20;

/// The first [`NAMES_LISTED`] of `names`, one per line, and how many more.
fn first_names(names: &[String]) -> String {
    let mut lines: Vec<String> = names.iter().take(NAMES_LISTED).cloned().collect();
    if names.len() > NAMES_LISTED {
        lines.push(format!("... and {} more", names.len() - NAMES_LISTED));
    }
    lines.join("\n  ")
}

/// The names in `a` that are not in `b` (both sorted).
fn missing_from(a: &[String], b: &[String]) -> Vec<String> {
    a.iter()
        .filter(|name| b.binary_search(name).is_err())
        .cloned()
        .collect()
}

/// Scan every `.lean` file under `root` (the `Mathlib/` directory of a
/// checkout) and under the `Archive/` and `Counterexamples/` directories
/// next to it, reusing [`scan_files`].
fn scan_checkout(root: &Path) -> CorpusScan {
    let checkout = root.parent().unwrap_or(root);
    let root_name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Mathlib".to_string());
    let mut top_dirs: Vec<String> = subdirectories(root)
        .iter()
        .filter_map(|d| d.file_name())
        .map(|n| format!("{root_name}/{}", n.to_string_lossy()))
        .collect();
    let mut files = lean_files_recursive(root);
    let mut files_on_disk = lean_files_on_disk(checkout, root);
    for extra in EXTRA_ROOTS {
        let dir = checkout.join(extra);
        if dir.is_dir() {
            top_dirs.push(extra.to_string());
            files.extend(lean_files_recursive(&dir));
            files_on_disk.extend(lean_files_on_disk(checkout, &dir));
        }
    }
    files_on_disk.sort();
    let reports = scan_files(checkout, &files);
    let mut files_scanned: Vec<String> = reports.iter().map(|r| r.file.clone()).collect();
    files_scanned.sort();
    CorpusScan {
        root_name,
        top_dirs,
        files_on_disk,
        files_scanned,
        table: DirTable::from_reports(&reports),
    }
}

/// The scan of the configured checkout, made once for all tests of this file
/// (they run in parallel in one process). `None` when no checkout is set up.
/// The Markdown table of the top-level groups is written next to the first
/// use, and its path printed.
fn corpus_scan() -> Option<&'static CorpusScan> {
    static SCAN: OnceLock<Option<CorpusScan>> = OnceLock::new();
    SCAN.get_or_init(|| {
        let Some(root) = mathlib4_root() else {
            println!("[SKIP] MATHLIB4_ROOT is not set and .env.mathlib does not name a checkout");
            return None;
        };
        let root = Path::new(&root);
        if !root.is_dir() {
            println!("[SKIP] Mathlib4 not found at {}", root.display());
            return None;
        }
        let scan = scan_checkout(root);
        let (held, full) = scan.table.counts();
        let groups = scan.table.groups(&scan.root_name, &scan.top_dirs);
        let path = std::env::temp_dir().join("oxilean_compat_groups.md");
        match std::fs::write(&path, groups_markdown(&groups, held, full)) {
            Ok(()) => println!("Group table written to {}", path.display()),
            Err(e) => println!("Could not write {}: {e}", path.display()),
        }
        Some(scan)
    })
    .as_ref()
}

/// Every top-level group has files, and parses at least [`MIN_GROUP_RATE`].
#[test]
#[ignore]
fn test_top_level_groups_compat() {
    let Some(scan) = corpus_scan() else {
        return;
    };
    let groups = scan.table.groups(&scan.root_name, &scan.top_dirs);
    println!("\nTop-level groups ({}):", groups.len());
    let mut problems = Vec::new();
    for (name, stats) in &groups {
        println!("  {name:<34} {}", figures_line(stats));
        if stats.files == 0 {
            problems.push(format!("{name}: no scanned file"));
        } else if stats.total > 0 && stats.rate() < MIN_GROUP_RATE {
            problems.push(format!("{name}: {}", figures_line(stats)));
        }
    }
    assert!(
        problems.is_empty(),
        "groups with no file or under {MIN_GROUP_RATE}%:\n  {}",
        problems.join("\n  ")
    );
}

/// Every directory at any depth with at least [`MIN_DIR_DECLS`] declarations
/// parses at least [`MIN_DIR_RATE`]; prints the lowest ones.
#[test]
#[ignore]
fn test_every_directory_compat() {
    let Some(scan) = corpus_scan() else {
        return;
    };
    let (held, full) = scan.table.counts();
    println!(
        "\n{held} directories hold declarations, {full} of them at 100% ({:.1}%)",
        percent(full, held)
    );
    println!(
        "The {LOWEST_LISTED} lowest (* = under {MIN_DIR_DECLS} declarations, not held to the minimum):"
    );
    for (name, stats) in scan.table.lowest(LOWEST_LISTED) {
        let mark = if stats.total < MIN_DIR_DECLS {
            '*'
        } else {
            ' '
        };
        println!("  {mark} {name:<52} {}", figures_line(stats));
    }
    let under = scan.table.under_minimum(MIN_DIR_RATE, MIN_DIR_DECLS);
    let lines: Vec<String> = under
        .iter()
        .map(|(name, stats)| format!("{name}: {}", figures_line(stats)))
        .collect();
    assert!(
        under.is_empty(),
        "{} directories with at least {MIN_DIR_DECLS} declarations are under {MIN_DIR_RATE}%:\n  {}",
        under.len(),
        lines.join("\n  ")
    );
}

/// The scan reported every `.lean` file on disk, and the groups add up to it.
#[test]
#[ignore]
fn test_scan_covers_every_file() {
    let Some(scan) = corpus_scan() else {
        return;
    };
    let scanned = scan.files_scanned.len();
    println!(
        "{} .lean files on disk, {scanned} scanned",
        scan.files_on_disk.len()
    );
    let not_scanned = missing_from(&scan.files_on_disk, &scan.files_scanned);
    let not_on_disk = missing_from(&scan.files_scanned, &scan.files_on_disk);
    assert!(
        not_scanned.is_empty() && not_on_disk.is_empty(),
        "{} .lean files on disk were not scanned (left out of the list, unreadable or not \
         UTF-8):\n  {}\n{} scanned files are not regular .lean files on disk (symbolic links?):\n  {}",
        not_scanned.len(),
        first_names(&not_scanned),
        not_on_disk.len(),
        first_names(&not_on_disk)
    );
    let grouped: usize = scan
        .table
        .groups(&scan.root_name, &scan.top_dirs)
        .iter()
        .map(|(_, s)| s.files)
        .sum();
    assert_eq!(
        grouped, scanned,
        "the top-level groups hold {grouped} files, the scan reported {scanned}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report for `file` with `total` declarations of which `ok` parsed.
    fn report(file: &str, total: usize, ok: usize) -> FileReport {
        FileReport {
            file: file.to_string(),
            stats: CorpusStats {
                files: 1,
                total,
                ok,
                trailing: 0,
                errors: total - ok,
            },
            ..FileReport::default()
        }
    }

    fn sample() -> DirTable {
        DirTable::from_reports(&[
            report("A/x.lean", 10, 10),
            report("A/B/y.lean", 10, 5),
            report("A/B/C/z.lean", 20, 10),
            report("A/E/empty.lean", 0, 0),
            report("D/w.lean", 4, 4),
            report("top.lean", 3, 3),
        ])
    }

    #[test]
    fn test_subtree_includes_nested_directories() {
        let table = sample();
        let a = table.figures("A");
        assert_eq!(
            (a.subtree.files, a.subtree.total, a.subtree.ok),
            (4, 40, 25)
        );
        assert_eq!((a.direct.files, a.direct.total), (1, 10));
        let b = table.figures("A/B");
        assert_eq!((b.subtree.total, b.subtree.ok), (30, 15));
        assert_eq!(b.direct.total, 10);
        let c = table.figures("A/B/C");
        assert_eq!((c.subtree.total, c.direct.total), (20, 20));
    }

    #[test]
    fn test_missing_directory_is_all_zero_and_bare_files_are_ignored() {
        let table = sample();
        assert_eq!(table.figures("Nope"), DirFigures::default());
        assert!(!table.dirs.contains_key(""));
    }

    #[test]
    fn test_directory_without_declarations_is_not_counted() {
        let table = sample();
        let names: Vec<&str> = table.with_declarations().iter().map(|(n, _)| *n).collect();
        assert_eq!(names, vec!["A", "A/B", "A/B/C", "D"]);
        assert!(table.dirs.contains_key("A/E"));
        assert_eq!(table.counts(), (4, 1));
    }

    #[test]
    fn test_lowest_orders_by_rate_then_size_then_name() {
        let table = DirTable::from_reports(&[
            report("Z/a.lean", 10, 5),
            report("Y/a.lean", 20, 10),
            report("X/a.lean", 20, 10),
            report("W/a.lean", 10, 9),
        ]);
        let names: Vec<&str> = table.lowest(3).iter().map(|(n, _)| *n).collect();
        assert_eq!(names, vec!["X", "Y", "Z"]);
        assert_eq!(table.lowest(10).len(), 4);
    }

    #[test]
    fn test_under_minimum_respects_the_declaration_threshold() {
        let table = sample();
        let under = table.under_minimum(60.0, 20);
        let names: Vec<&str> = under.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, vec!["A/B", "A/B/C"]);
        let small = table.under_minimum(60.0, 31);
        assert!(small.is_empty());
    }

    #[test]
    fn test_disk_walk_finds_nested_files_and_differences() {
        let base =
            std::env::temp_dir().join(format!("oxilean_compat_disk_walk_{}", std::process::id()));
        let nested = base.join("Root").join("A").join("B");
        let created = std::fs::create_dir_all(&nested)
            .and_then(|()| std::fs::write(base.join("Root").join("top.lean"), "x"))
            .and_then(|()| std::fs::write(nested.join("deep.lean"), "x"))
            .and_then(|()| std::fs::write(nested.join("notes.md"), "x"));
        assert!(created.is_ok(), "could not create {}", base.display());
        let found = lean_files_on_disk(&base, &base.join("Root"));
        let listed = lean_files_recursive(&base.join("Root"));
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(found, vec!["Root/A/B/deep.lean", "Root/top.lean"]);
        assert_eq!(listed.len(), found.len());
        let scanned = vec!["Root/top.lean".to_string()];
        assert_eq!(missing_from(&found, &scanned), vec!["Root/A/B/deep.lean"]);
        assert!(missing_from(&scanned, &found).is_empty());
        let many: Vec<String> = (0..25).map(|i| format!("f{i:02}")).collect();
        let text = first_names(&many);
        assert!(text.contains("f19") && !text.contains("f20"));
        assert!(text.ends_with("... and 5 more"));
    }

    #[test]
    fn test_groups_include_loose_files_and_empty_directories() {
        let table = DirTable::from_reports(&[
            report("Mathlib/A/x.lean", 4, 4),
            report("Mathlib/A/B/y.lean", 6, 3),
            report("Mathlib/top.lean", 2, 2),
        ]);
        let top = vec!["Mathlib/A".to_string(), "Mathlib/Gone".to_string()];
        let groups = table.groups("Mathlib", &top);
        assert_eq!(groups.len(), 3);
        assert_eq!((groups[0].0.as_str(), groups[0].1.total), ("Mathlib/A", 10));
        assert_eq!(groups[1].1.files, 0);
        assert_eq!(groups[2].0, "Mathlib/*.lean");
        let text = groups_markdown(&groups, 2, 1);
        assert!(text.contains("| `Mathlib/A` | 2 | 10 | 7 | 70.000 % |"));
        assert!(text.contains("2 directories hold declarations, 1 of them at 100 %"));
    }
}
