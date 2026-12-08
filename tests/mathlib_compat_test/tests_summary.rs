//! Overall summary test and debug tests.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::corpus::{
    all_decls_tsv, failures_tsv, kind_stats, lean_files_flat, lean_files_recursive, percent,
    scan_files, scan_files_keeping_all, total_stats, CorpusStats, FileReport,
};
use super::extract::DeclKind;
use super::normalize::normalize_lean4_to_oxilean;
use super::survival::{lost_tsv, survival_stats, SurvivalStats};
use super::test_infra::{mathlib4_root, try_parse_decl};
use super::tests_tools::env_path;

/// Lowest overall parse rate the summary accepts, in percent.
///
/// The rate counts a declaration only when the parser consumed all of it. The
/// floor sits a little below the measured rate so that a regression in the
/// normalizer or the parser fails this test instead of only lowering a number
/// in its output.
const MIN_OVERALL_RATE: f64 = 99.0;

/// Number of distinct failure messages listed in the summary.
const TOP_MESSAGES: usize = 30;

/// One top-level part of a Mathlib4 checkout and the `.lean` files in it.
pub(super) struct Group {
    pub(super) name: String,
    pub(super) files: Vec<PathBuf>,
}

/// Split a Mathlib4 checkout into its top-level parts.
///
/// `root` is the `Mathlib/` directory of the checkout and `checkout` the
/// directory that contains it. Every directory in `root` is one group, the
/// `.lean` files directly in `root` form one more, and the `Archive/` and
/// `Counterexamples/` trees next to `root` are scanned as well. Reading the
/// directory instead of keeping a list means that a top-level directory added
/// to Mathlib later is measured without a change here.
pub(super) fn corpus_groups(root: &Path, checkout: &Path) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    let root_name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Mathlib".to_string());
    for dir in dirs {
        let Some(name) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        groups.push(Group {
            name: format!("{root_name}/{name}"),
            files: lean_files_recursive(&dir),
        });
    }
    groups.push(Group {
        name: format!("{root_name}/*.lean"),
        files: lean_files_flat(root),
    });
    for extra in ["Archive", "Counterexamples"] {
        let dir = checkout.join(extra);
        if dir.is_dir() {
            groups.push(Group {
                name: extra.to_string(),
                files: lean_files_recursive(&dir),
            });
        }
    }
    groups.retain(|g| !g.files.is_empty());
    groups
}

/// Commit and commit date of the git checkout at `checkout`, for the report.
fn mathlib_revision(checkout: &Path) -> String {
    let git = |args: &[&str]| -> Option<String> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(checkout)
            .args(args)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (!text.is_empty()).then_some(text)
    };
    match (
        git(&["rev-parse", "HEAD"]),
        git(&["log", "-1", "--format=%cs"]),
    ) {
        (Some(commit), Some(date)) => format!("{commit} ({date})"),
        (Some(commit), None) => commit,
        _ => "unknown (not a git checkout)".to_string(),
    }
}

/// One table row of the summary.
fn stats_row(name: &str, stats: &CorpusStats) -> String {
    format!(
        "{name:<34} {:>6} {:>8} {:>8} {:>8.3}% {:>9} {:>7}",
        stats.files,
        stats.total,
        stats.ok,
        stats.rate(),
        stats.trailing,
        stats.errors
    )
}

/// The operand-survival part of the summary: how many parsed declarations
/// kept every identifier of their statement, and how many lost one.
///
/// `total` is the number of declarations, parsed or not.
fn survival_lines(stats: &SurvivalStats, total: usize) -> Vec<String> {
    vec![
        format!(
            "Complete (every identifier kept): {} of {} parsed ({:.3}%)",
            stats.complete(),
            stats.checked,
            percent(stats.complete(), stats.checked)
        ),
        format!(
            "Parsed and complete:              {} of {} declarations ({:.3}%)",
            stats.complete(),
            total,
            percent(stats.complete(), total)
        ),
        format!("An identifier is gone:            {}", stats.gone),
        format!(
            "An identifier occurs fewer times: {} (marked ~)",
            stats.fewer
        ),
        format!(
            "Only universe levels gone:        {} (declared)",
            stats.universe_only
        ),
        format!(
            "Only head instance binders gone:  {} (declared)",
            stats.instance_only
        ),
    ]
}

/// The per-keyword part of the summary: one row per declaration keyword.
fn kind_lines(reports: &[FileReport]) -> Vec<String> {
    let kinds = kind_stats(reports);
    let mut lines = vec![format!(
        "{:<12} {:>8} {:>8} {:>9} {:>7}",
        "keyword", "decls", "parsed", "rate", "failed"
    )];
    for kind in DeclKind::ALL {
        if let Some(stats) = kinds.get(&kind) {
            lines.push(format!(
                "{:<12} {:>8} {:>8} {:>8.3}% {:>7}",
                kind.keyword(),
                stats.total,
                stats.ok,
                stats.rate(),
                stats.failed()
            ));
        }
    }
    lines
}

/// Scan a whole Mathlib4 checkout and report the parse rate.
///
/// Needs `MATHLIB4_ROOT` (or `.env.mathlib`) to point at the `Mathlib/`
/// directory of a checkout. Environment variables:
///
/// - `MATHLIB_COMPAT_DUMP=<file>`: write every declaration that did not parse
///   to `<file>`, tab-separated, one per line.
/// - `MATHLIB_COMPAT_ALL=<file>`: write every declaration, parsed or not, with
///   its normalized text to `<file>`.
/// - `MATHLIB_COMPAT_LOST=<file>`: write every parsed declaration that lost an
///   identifier of its statement (see [`super::survival`]) to `<file>`,
///   tab-separated: `file`, the lost identifiers (the gone ones, then the
///   ones that occur fewer times, each marked `~`), `decl`, `normalized`.
#[test]
#[ignore]
fn test_overall_compat_summary() {
    let Some(mathlib4_root) = mathlib4_root() else {
        println!("[SKIP] MATHLIB4_ROOT is not set and .env.mathlib does not name a checkout");
        return;
    };
    let root = Path::new(&mathlib4_root);
    if !root.is_dir() {
        println!("[SKIP] Mathlib4 not found at {mathlib4_root}");
        return;
    }
    let checkout = root.parent().unwrap_or(root);
    let revision = mathlib_revision(checkout);
    let groups = corpus_groups(root, checkout);
    let all_out = env_path("MATHLIB_COMPAT_ALL");

    let header = format!(
        "{:<34} {:>6} {:>8} {:>8} {:>9} {:>9} {:>7}",
        "group", "files", "decls", "parsed", "rate", "leftover", "errors"
    );
    let mut table = vec![header.clone(), "-".repeat(header.len())];
    let mut total = CorpusStats::default();
    let mut reports: Vec<FileReport> = Vec::new();
    for group in &groups {
        let group_reports = if all_out.is_some() {
            scan_files_keeping_all(checkout, &group.files)
        } else {
            scan_files(checkout, &group.files)
        };
        let stats = total_stats(&group_reports);
        table.push(stats_row(&group.name, &stats));
        total.add(&stats);
        reports.extend(group_reports);
    }
    table.push("-".repeat(header.len()));
    table.push(stats_row("TOTAL", &total));

    // Failure messages, most frequent first.
    let mut by_message: HashMap<&str, usize> = HashMap::new();
    for failure in reports.iter().flat_map(|r| r.failures.iter()) {
        *by_message.entry(failure.message.as_str()).or_insert(0) += 1;
    }
    let mut messages: Vec<(&str, usize)> = by_message.into_iter().collect();
    messages.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));

    println!("\n========================================");
    println!("OVERALL MATHLIB4 COMPAT SUMMARY");
    println!("========================================");
    println!("Mathlib4 revision: {revision}");
    println!("Checkout: {}", checkout.display());
    println!();
    for line in &table {
        println!("{line}");
    }
    println!();
    println!(
        "Parsed to the end of the input: {} of {} declarations ({:.3}%)",
        total.ok,
        total.total,
        total.rate()
    );
    println!(
        "Parsed with leftover tokens:    {} (accepted by `parse_decl` alone: {} = {:.3}%)",
        total.trailing,
        total.lenient_ok(),
        total.lenient_rate()
    );
    println!("Rejected:                       {}", total.errors);
    let survival = survival_lines(&survival_stats(&reports), total.total);
    println!("\nOperand survival of the parsed declarations:");
    for line in &survival {
        println!("{line}");
    }
    let by_keyword = kind_lines(&reports);
    println!("\nBy declaration keyword:");
    for line in &by_keyword {
        println!("{line}");
    }
    if !messages.is_empty() {
        println!("\nMost frequent failure messages:");
        for (message, count) in messages.iter().take(TOP_MESSAGES) {
            println!("  {count:>6}  {message}");
        }
        if messages.len() > TOP_MESSAGES {
            println!(
                "  ... and {} more distinct messages",
                messages.len() - TOP_MESSAGES
            );
        }
    }
    println!("========================================\n");

    if let Some(out) = env_path("MATHLIB_COMPAT_DUMP") {
        std::fs::write(&out, failures_tsv(&reports))
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
        println!("Failures written to {}", out.display());
    }
    if let Some(out) = &all_out {
        std::fs::write(out, all_decls_tsv(&reports))
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
        println!("All declarations written to {}", out.display());
    }
    if let Some(out) = env_path("MATHLIB_COMPAT_LOST") {
        std::fs::write(&out, lost_tsv(&reports))
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
        println!(
            "Declarations that lost an identifier written to {}",
            out.display()
        );
    }

    let mut report = String::from("# OxiLean Mathlib4 Parser Compatibility Report\n\n");
    report.push_str(&format!("Mathlib4 revision: {revision}\n\n"));
    report.push_str("## Summary\n\n");
    report.push_str(&format!("- Files processed: {}\n", total.files));
    report.push_str(&format!("- Declarations tested: {}\n", total.total));
    report.push_str(&format!(
        "- Parsed to the end of the input: {} ({:.3}%)\n",
        total.ok,
        total.rate()
    ));
    report.push_str(&format!(
        "- Parsed with leftover tokens: {}\n",
        total.trailing
    ));
    report.push_str(&format!("- Rejected: {}\n\n", total.errors));
    report.push_str("## Operand survival of the parsed declarations\n\n");
    for line in &survival {
        report.push_str(&format!(
            "- {}\n",
            line.split_whitespace().collect::<Vec<_>>().join(" ")
        ));
    }
    report.push('\n');
    report.push_str("## By top-level directory\n\n```text\n");
    for line in &table {
        report.push_str(line);
        report.push('\n');
    }
    report.push_str("```\n\n## By declaration keyword\n\n```text\n");
    for line in &by_keyword {
        report.push_str(line);
        report.push('\n');
    }
    report.push_str("```\n");
    let report_path = std::env::temp_dir().join("oxilean_compat_report.md");
    match std::fs::write(&report_path, &report) {
        Ok(()) => println!("Report written to {}", report_path.display()),
        Err(e) => println!("Could not write {}: {e}", report_path.display()),
    }

    assert!(
        total.total > 0,
        "no declarations were found under {}",
        root.display()
    );
    assert!(
        total.rate() >= MIN_OVERALL_RATE,
        "overall parse rate {:.3}% ({}/{}) is below the floor of {MIN_OVERALL_RATE}%",
        total.rate(),
        total.ok,
        total.total
    );
}
#[test]
#[allow(dead_code)]
fn test_debug_bigunion() {
    let decl = "theorem iUnion_setOf (P : \u{03B9} \u{2192} \u{03B1} \u{2192} Prop) : \u{22C3} i, { x : \u{03B1} | P i x } = { x : \u{03B1} | \u{2203} i, P i x } := by ext; exact mem_iUnion";
    let normalized = normalize_lean4_to_oxilean(decl);
    println!("Normalized: {normalized}");
    let ok = try_parse_decl(&normalized);
    println!("Parse OK: {ok}");
}
#[test]
#[allow(dead_code)]
fn test_debug_have_in_type() {
    let decl =
        "theorem natCast_eq_mk {m n : \u{2115}} (h : m < n) : have : NeZero n := \u{27E8}Nat.ne_zero_of_lt h\u{27E9}";
    let normalized = normalize_lean4_to_oxilean(decl);
    println!("Normalized natCast: {normalized}");
    let ok = try_parse_decl(&normalized);
    println!("Parse OK: {ok}");
    let decl2 = "lemma _root_.finCongr_eq_equivCast (h : n = m) : finCongr h = .cast (h \u{25B8} rfl) := by subst h; simp";
    let normalized2 = normalize_lean4_to_oxilean(decl2);
    println!("Normalized finCongr: {normalized2}");
    let ok2 = try_parse_decl(&normalized2);
    println!("Parse OK: {ok2}");
    let decl3 =
        "theorem card_perms_of_finset : \u{2200} s : Finset \u{03B1}, #(permsOfFinset s) = (#s)! := by simp";
    let normalized3 = normalize_lean4_to_oxilean(decl3);
    println!("Normalized card_perms: {normalized3}");
    let ok3 = try_parse_decl(&normalized3);
    println!("Parse OK: {ok3}");
}
#[test]
#[allow(dead_code)]
fn test_debug_remaining() {
    let decls = vec![
        "theorem cons_val_two (x : \u{03B1}) (u : Fin m.succ.succ \u{2192} \u{03B1}) : vecCons x u 2 = vecHead (vecTail u) := rfl",
        "lemma iInter_sum {s : \u{03B1} \u{2295} \u{03B2} \u{2192} Set \u{03B3}} : \u{22C2} x, s x = (\u{22C2} x, s (.inl x)) \u{2229} \u{22C2} x, s (.inr x) := iInf_sup_eq",
        "lemma iUnion_sum {s : \u{03B1} \u{2295} \u{03B2} \u{2192} Set \u{03B3}} : \u{22C3} x, s x = (\u{22C3} x, s (.inl x)) \u{222A} \u{22C3} x, s (.inr x) := iSup_sup_eq",
        "theorem iUnion_eq_range_sigma (s : \u{03B1} \u{2192} Set \u{03B2}) : \u{22C3} i, s i = range fun a : \u{03A3} i, s i => a.2 := by ext; exact mem_iUnion",
        "theorem iUnion_eq_range_psigma (s : \u{03B9} \u{2192} Set \u{03B2}) : \u{22C3} i, s i = range fun a : \u{03A3}' i, s i => a.2 := by ext; exact mem_iUnion",
        "theorem or_le : \u{2200} {x y z}, x \u{2264} z \u{2192} y \u{2264} z \u{2192} (x || y) \u{2264} z := by decide",
        "lemma pairwise_iff_lt (hp : Symmetric p) : Pairwise p \u{2194} \u{2200} \u{2983}a b\u{2984}, a < b \u{2192} p a b := by simp",
        "lemma Finite.pi' (ht : \u{2200} i, (t i).Finite) : {f : \u{2200} i, \u{03BA} i | \u{2200} i, f i \u{2208} t i}.Finite := by simp",
        "theorem iUnion_of_singleton_coe (s : Set \u{03B1}) : \u{22C3} i : s, ({(i : \u{03B1})} : Set \u{03B1}) = s := by simp",
        "\u{2200} {x y z}, x \u{2264} z \u{2192} y \u{2264} z",
        "theorem test_fin_type : forall (u : Fin (m.succ).succ -> \u{03B1}), vecHead u = u := sorry",
        "theorem test_fin2 : forall (u : Fin m.succ.succ -> \u{03B1}), u = u := sorry",
        "theorem test_sigma_fun : forall (a : Sigma i, s i), a = a := sorry",
        "theorem sSup_iUnion (t : \u{03B9} \u{2192} Set \u{03B2}) : sSup (\u{22C3} i, t i) = \u{2A06} i, sSup (t i) := by simp",
        "theorem ne_key {a} {l : List (Sigma \u{03B2})} : a \u{2209} l.keys \u{2194} \u{2200} s : Sigma \u{03B2}, s \u{2208} l \u{2192} a \u{2260} s.fst := by simp",
        "theorem coe_image_of_subset {s t : Set \u{03B1}} (h : t \u{2286} s) : (\u{2191}) '' { x : \u{2191}s | \u{2191}x \u{2208} t } = t := by simp",
        "theorem sSup_sUnion (s : Set (Set \u{03B2})) : sSup (\u{22C3}\u{2080} s) = \u{2A06} t \u{2208} s, sSup t := by simp",
        "theorem finprod_one : (\u{220F}\u{1D1F} _ : \u{03B1}, (1 : M)) = 1 := by simp",
        "theorem finprod_of_isEmpty [IsEmpty \u{03B1}] (f : \u{03B1} \u{2192} M) : \u{220F}\u{1D1F} i, f i = 1 := by simp",
        "theorem mul_prod_removeNth i (f : Fin (n + 1) \u{2192} M) : f i * \u{220F} j, removeNth i f j = \u{220F} j, removeNth i f j := by simp",
        "theorem sum_moebius_mul_log_eq {n : \u{2115}} : (\u{2211} d \u{2208} n.divisors, (\u{03BC} d : \u{211D}) * log d) = 0 := by simp",
        "theorem test_dot_paren : forall (n : Nat), BigSum n.divisors (fun d -> d) = 0 := sorry",
        "axiom test_n_dot : forall (n : Nat), n.divisors = n.divisors",
        "def test_bigsum_inner : BigSum (n.divisors) (fun d -> d) := sorry",
    ];
    for decl in &decls {
        let normalized = normalize_lean4_to_oxilean(decl);
        let ok = try_parse_decl(&normalized);
        println!("OK={ok}: {normalized}");
    }
}
#[test]
#[allow(dead_code)]
fn test_debug_tactic_remaining() {
    let decls = vec![
        "theorem nth_of_forall_not {n : \u{2115}} (hp : \u{2200} n' \u{2265} n, \u{00AC}p n') : nth p n = 0 := by simp",
        "theorem indicator_apply [DecidableEq \u{03B9}] : indicator s f i = if hi : i \u{2208} s then f \u{27E8}i, hi\u{27E9} else 0 := by simp",
        "lemma mul_def (x y : \u{2A02}[R] i, A i) : x * y = mul x y := rfl",
        "theorem sum_four_squares (n : \u{2115}) : \u{2203} a b c d : \u{2115}, a ^ 2 + b ^ 2 + c ^ 2 + d ^ 2 = n := by simp",
        "theorem isIntegral_exp_rat_mul_pi_mul_I (q : \u{211A}) : IsIntegral \u{2124} <| exp <| q * \u{03C0} * I := by simp",
        "theorem interval_average_symm (f : \u{211D} \u{2192} E) (a b : \u{211D}) : (\u{2A0D} x in a..b, f x) = \u{2A0D} x in b..a, f x := by simp",
        "theorem test1 : a  Mem  s = a := sorry",
        "theorem shadow_singleton (a : \u{03B1}) : \u{2202} {{a}} = {\u{2205}} := by simp",
        "theorem primorial_succ {n : \u{2115}} (hn1 : n \u{2260} 1) (hn : Odd n) : (n + 1)# = n# := by simp",
        "theorem nhds_zero : \u{1D4DD} (0 : \u{0393}\u{2080}) = \u{2A05} \u{03B3} \u{2260} 0, \u{1D4DF} (Iio \u{03B3}) := by simp",
        "theorem cofinite_limsup : limsup s cofinite = { x | { n | x \u{2208} s n }.Infinite } := by simp",
        "theorem piecewise_empty [\u{2200} i : \u{03B9}, Decidable (i \u{2208} (\u{2205} : Finset \u{03B9}))] : piecewise \u{2205} f g = g := by simp",
        "theorem integral_bern : \u{222B} x : \u{211D} in 0..1, bernoulliFun k x = if k = 0 then 1 else 0 := by simp",
    ];
    for decl in &decls {
        let normalized = normalize_lean4_to_oxilean(decl);
        let ok = try_parse_decl(&normalized);
        println!("OK={ok}: {normalized}");
    }
}
/// Extract OxiLean definition names from a Rust source file.
///
/// Looks for `Name::str("...")` patterns which are how OxiLean std library
/// registers kernel definitions/theorems.
#[allow(dead_code)]
fn extract_oxilean_names_from_rust(content: &str) -> Vec<String> {
    let mut names = Vec::new();
    let prefix = "Name::str(\"";
    let mut rest = content;
    while let Some(pos) = rest.find(prefix) {
        rest = &rest[pos + prefix.len()..];
        if let Some(end) = rest.find('"') {
            let name = rest[..end].to_string();
            if !name.is_empty() && name.len() < 80 {
                names.push(name);
            }
        }
    }
    names
}
