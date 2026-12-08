//! The sites of the verdict (section 2.10 of the design): every place outside `src/verdict/`
//! that asks for a certificate (a call of a `certify_*` function, or of one of the [`HELPERS`]
//! that ask for one on behalf of their caller: the walker's `confirmed` / `goal_shape` /
//! `shape_failure` with a class or a goal shape, its mismatch helpers of `leaf_distinct.rs`, the
//! term-mode checks of `elaborate/mismatch.rs`) is a row of
//! `tests/verdict/sites.tsv`. Every row names a fixture (recorded with real Lean 4.37) and a
//! declaration of it (or `@N`, the command without a name at line N) where Lean reports an
//! error (a warning, for a written `sorry`) that starts with the row's head, and where OxiLean
//! charges the user with the same words.
//!
//! A new site without a row, or a row whose site is gone, fails the test: a certificate is only
//! issued where a recorded message of Lean shows the class.

#[path = "step_oracle/records.rs"]
#[allow(dead_code)]
mod records;

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions, Severity};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The helpers of the walker that ask for a certificate on behalf of their caller: a call of
/// one with a class or a shape is a site of its own.
const HELPERS: &[&str] = &[
    "confirmed",
    "goal_shape",
    "shape_failure",
    "mismatch_failure",
    "assumption_failure",
    "apply_failure",
];

/// The term-mode checks of `elaborate/mismatch.rs`, called by their module path
/// (`mismatch::ensure_type(`): each call asks for a certificate of certain distinctness.
const TERM_HELPERS: &[&str] = &["ensure_argument", "ensure_type", "elaborate_body"];

/// A site: (file under `src/`, enclosing function, callee, class or shape, `-` for none).
type Site = (String, String, String, String);

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The name of the function defined on `line`, if it defines one.
fn defined_fn(line: &str) -> Option<String> {
    let t = line.trim_start();
    let at = t.find("fn ")?;
    let before = &t[..at];
    let ok = before.is_empty()
        || before
            .split_whitespace()
            .all(|w| w.starts_with("pub") || matches!(w, "const" | "async" | "unsafe"));
    if !ok {
        return None;
    }
    let name: String = t[at + 3..]
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// The class, the shape or the place named in `text` (`ConfirmedClass::X`, `GoalShape::X`,
/// `MismatchPlace::X`), `-` if none.
fn class_in(text: &str) -> String {
    for marker in ["ConfirmedClass::", "GoalShape::", "MismatchPlace::"] {
        if let Some(at) = text.find(marker) {
            let name: String = text[at + marker.len()..]
                .chars()
                .take_while(|c| c.is_alphanumeric())
                .collect();
            return name;
        }
    }
    "-".to_string()
}

/// The callees called on `line`: `certify_*` and the helpers (as a method call).
fn callees(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("certify_") {
        let name: String = rest[at..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let after = &rest[at + name.len()..];
        if after.starts_with('(') && !rest[..at].trim_end().ends_with("fn") {
            out.push(name.clone());
        }
        rest = after;
    }
    for helper in HELPERS {
        if line.contains(&format!(".{helper}(")) {
            out.push((*helper).to_string());
        }
    }
    for helper in TERM_HELPERS {
        if line.contains(&format!("mismatch::{helper}(")) {
            out.push((*helper).to_string());
        }
    }
    out
}

/// Every site of the crate outside `src/verdict/`.
fn scan() -> BTreeSet<Site> {
    let root = src_dir();
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let mut sites = BTreeSet::new();
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if rel.starts_with("verdict/") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        let mut current = String::from("-");
        for (i, line) in lines.iter().enumerate() {
            if let Some(name) = defined_fn(line) {
                current = name;
            }
            let code = line.split("//").next().unwrap_or_default();
            for callee in callees(code) {
                // The class may stand on the next lines of a call that rustfmt broke (the
                // mismatch helpers take up to eight arguments, one per line).
                let window = lines[i..lines.len().min(i + 10)].join(" ");
                let after = window.find(&callee).map_or("", |at| &window[at..]);
                sites.insert((rel.clone(), current.clone(), callee, class_in(after)));
            }
        }
    }
    sites
}

/// A row of `sites.tsv`: the site and its evidence.
struct Row {
    site: Site,
    fixture: String,
    declaration: String,
    head: String,
}

fn rows() -> Vec<Row> {
    let text = include_str!("verdict/sites.tsv");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c.len() == 7).then(|| Row {
                site: (c[0].into(), c[1].into(), c[2].into(), c[3].into()),
                fixture: c[4].into(),
                declaration: c[5].into(),
                head: c[6].into(),
            })
        })
        .collect()
}

#[test]
fn every_site_has_a_row_and_every_row_a_site() {
    let found = scan();
    let listed: BTreeSet<Site> = rows().into_iter().map(|r| r.site).collect();
    assert!(found.len() >= 8, "the scan found too few sites: {found:?}");
    let missing: Vec<_> = found.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&found).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "sites without a row of tests/verdict/sites.tsv: {missing:#?}\nrows without a site: {stale:#?}"
    );
}

#[test]
fn every_row_is_backed_by_lean_and_shown_with_its_words() {
    let mut failures = Vec::new();
    for row in rows() {
        let src = records::source(&row.fixture);
        let recs = records::load(&row.fixture);
        // A declaration, or `@N`: the command at line N (1-based) of a command without a name.
        let at_line: Option<usize> = row
            .declaration
            .strip_prefix('@')
            .and_then(|n| n.parse().ok());
        let line_start =
            |line: usize| -> usize { src.split_inclusive('\n').take(line - 1).map(str::len).sum() };
        let range = match at_line {
            Some(line) => {
                let lo = line_start(line);
                Some((lo, lo + src[lo..].find('\n').unwrap_or(src.len() - lo)))
            }
            None => recs
                .decls
                .iter()
                .find(|d| d.name.as_deref() == Some(row.declaration.as_str()))
                .map(|d| d.bytes),
        };
        let lean = recs.msgs.iter().any(|m| {
            matches!(m.severity.as_str(), "error" | "warning")
                && m.text.starts_with(&row.head)
                && range.is_none_or(|(lo, hi)| lo <= m.bytes.0 && m.bytes.0 <= hi)
        });
        if !lean {
            failures.push(format!(
                "{:?}: {} has no error of Lean starting with {:?} in {}",
                row.site, row.fixture, row.head, row.declaration
            ));
            continue;
        }
        let (mut env, _) = environment(EnvSetup::Prelude);
        let file = elaborate_source(&src, &mut env, &FrontendOptions::default());
        let index = match (at_line, range) {
            (Some(_), Some((lo, _))) => file
                .decls
                .iter()
                .position(|d| d.bytes.start <= lo && lo < d.bytes.end.max(d.bytes.start + 1)),
            _ => file.decls.iter().position(|d| {
                d.name.as_deref().is_some_and(|n| {
                    n == row.declaration || n.ends_with(&format!(".{}", row.declaration))
                })
            }),
        };
        let shown = index.is_some_and(|index| {
            file.diagnostics.iter().any(|d| {
                d.decl == Some(index)
                    && d.blame.is_user()
                    && matches!(d.severity, Severity::Error | Severity::Warning)
                    && d.message.starts_with(&row.head)
            })
        });
        if !shown {
            let near: Vec<String> = file
                .diagnostics
                .iter()
                .filter(|d| index.is_some() && d.decl == index)
                .map(|d| d.message.lines().next().unwrap_or_default().to_string())
                .collect();
            failures.push(format!(
                "{:?}: OxiLean charges no user error {:?} in {} {} (shows {near:?})",
                row.site, row.head, row.fixture, row.declaration
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_scanner_reads_calls_and_classes() {
    assert_eq!(
        callees("    match certify_confirmed(ConfirmedClass::ScopeVariable, true) {"),
        vec!["certify_confirmed".to_string()]
    );
    assert!(callees("pub fn certify_confirmed(class: ConfirmedClass) {").is_empty());
    assert_eq!(
        callees("let k = self.goal_shape(GoalShape::NoGoals);"),
        vec!["goal_shape"]
    );
    assert_eq!(class_in("goal_shape(GoalShape::NoGoals);"), "NoGoals");
    assert_eq!(
        callees("    super::mismatch::ensure_type(ctx, &e, ety, &body.span)?;"),
        vec!["ensure_type"]
    );
    assert_eq!(
        class_in("certify_distinct(MismatchPlace::Unify, e)"),
        "Unify"
    );
    assert_eq!(
        defined_fn("    pub(super) fn shape_failure("),
        Some("shape_failure".into())
    );
    assert_eq!(defined_fn("    let f = |x| x;"), None);
}
