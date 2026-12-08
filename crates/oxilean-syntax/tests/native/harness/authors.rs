//! **The oracle author's two other files** (W10 decision N5.2 point 5): the branch list
//! `branches.tsv` and the antiquotation list `antiquots.tsv` of one author step, and the two
//! checks a family's replay runs on them.
//!
//! * `branches.tsv`: `label <TAB> Lean file:line <TAB> what it does`. The **label check** (N5.2
//!   points 5 and 7, gate G-BR's label part): every label has at least one case (author's or
//!   porter's file of the same step directory) whose `covers` names it, and every label a case
//!   names is a label of the file. A label no input can reach is **exempt** when it carries both
//!   marks of the orchestrator's rule: its name ends in [`UNREACHABLE_SUFFIX`] and its third
//!   column starts with [`UNREACHABLE_MARK`] followed by the reason (non-empty). A label with
//!   only one of the two marks, an exempt label that a case names, and a label written twice are
//!   errors. The exempt labels are counted per directory (the family test pins the count).
//! * `antiquots.tsv`: `native <TAB> name <TAB> kind <TAB> anonymous <TAB> is_pseudo_kind <TAB>
//!   behavior <TAB> in_info <TAB> Lean file:line` (N4.2 point 3), spelled as Lean writes the
//!   values: Booleans `true`/`false`, the behaviour `default`/`acceptLhs`
//!   (`Lean.Parser.AntiquotBehavior`), `name` empty for an antiquotation whose name is an argument
//!   of the native (scriptParser's `antiquotName`), `kind` in `Name.toString` form. The
//!   **antiquotation check** compares the union of a family's files (all step directories) with
//!   the registry's [`AntiquotUse`] constants of the family, per native, field by field (see
//!   [`check_antiquots`] for the rule on natives not ported yet).
//!
//! In all three files empty lines and lines starting with `#` are skipped, and a first line
//! whose first field is the column name (`label`, `native`) is a header.

use super::cases::NativeCase;
use oxilean_syntax::native::registry::{
    AntiquotBehavior, AntiquotUse, Family, NativeFunc, FAMILIES,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The author's branch list of a step directory.
pub const BRANCHES_FILE: &str = "branches.tsv";
/// The author's antiquotation list of a step directory.
pub const ANTIQUOTS_FILE: &str = "antiquots.tsv";
/// The end of the name of a label no input can reach.
pub const UNREACHABLE_SUFFIX: &str = "-unreachable";
/// The start of the third column of a label no input can reach (followed by the reason).
pub const UNREACHABLE_MARK: &str = "UNREACHABLE";

/// One row of `branches.tsv`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// The label.
    pub label: String,
    /// `file:line` of the Lean source.
    pub lean: String,
    /// What the branch does.
    pub what: String,
    /// Where it is written.
    pub origin: String,
}

/// The data lines of an author file: `(origin, fields)`, without comments, empty lines and the
/// header (a first data line whose first field is `header`).
fn rows<'a>(label: &str, text: &'a str, header: &str) -> Vec<(String, Vec<&'a str>)> {
    let mut out = Vec::new();
    let mut first = true;
    for (i, line) in text.lines().enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if first && fields.first() == Some(&header) {
            first = false;
            continue;
        }
        first = false;
        out.push((format!("{label}:{}", i + 1), fields));
    }
    out
}

/// Reads a `branches.tsv` text.
pub fn parse_branches(label: &str, text: &str) -> Result<Vec<Branch>, String> {
    rows(label, text, "label")
        .into_iter()
        .map(|(origin, fields)| {
            let [l, lean, what] = fields.as_slice() else {
                return Err(format!(
                    "{origin}: {} fields, expected 3 (label, Lean file:line, what it does)",
                    fields.len()
                ));
            };
            if l.is_empty() {
                return Err(format!("{origin}: empty label"));
            }
            Ok(Branch {
                label: (*l).to_owned(),
                lean: (*lean).to_owned(),
                what: (*what).to_owned(),
                origin,
            })
        })
        .collect()
}

/// What the label check found in one step directory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LabelReport {
    /// Labels of `branches.tsv`.
    pub labels: usize,
    /// Exempt labels (both marks of the rule), by name.
    pub exempt: Vec<String>,
    /// Every violation, one message each.
    pub errors: Vec<String>,
}

/// Whether a branch carries the name mark and whether it carries the reason mark (with a
/// non-empty reason).
fn marks(b: &Branch) -> (bool, bool) {
    let named = b.label.ends_with(UNREACHABLE_SUFFIX);
    let reasoned = b
        .what
        .strip_prefix(UNREACHABLE_MARK)
        .is_some_and(|reason| !reason.trim_start_matches([' ', ':', '-']).trim().is_empty());
    (named, reasoned)
}

/// The label check of one step directory (its branch list and all its cases).
pub fn check_labels(branches: &[Branch], cases: &[NativeCase]) -> LabelReport {
    let mut report = LabelReport {
        labels: branches.len(),
        ..LabelReport::default()
    };
    let mut by_label: BTreeMap<&str, &Branch> = BTreeMap::new();
    for b in branches {
        if let Some(first) = by_label.insert(b.label.as_str(), b) {
            report.errors.push(format!(
                "label {} written twice ({} and {})",
                b.label, first.origin, b.origin
            ));
        }
    }
    let mut covered: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for case in cases {
        for label in &case.covers {
            covered
                .entry(label.as_str())
                .or_default()
                .push(case.id.as_str());
            if !by_label.contains_key(label.as_str()) {
                report.errors.push(format!(
                    "case {} ({}) names the label {label}, which {BRANCHES_FILE} does not have",
                    case.id, case.origin
                ));
            }
        }
    }
    for (label, b) in &by_label {
        let cases_of = covered.get(label);
        match marks(b) {
            (true, true) => {
                if let Some(ids) = cases_of {
                    report.errors.push(format!(
                        "label {label} ({}) is marked unreachable, but the cases {ids:?} name it",
                        b.origin
                    ));
                }
                report.exempt.push((*label).to_owned());
            }
            (true, false) => report.errors.push(format!(
                "label {label} ({}) ends in {UNREACHABLE_SUFFIX}, but its third column does not \
                 start with {UNREACHABLE_MARK} and a reason",
                b.origin
            )),
            (false, true) => report.errors.push(format!(
                "label {label} ({}) has the reason {UNREACHABLE_MARK}, but its name does not end \
                 in {UNREACHABLE_SUFFIX}",
                b.origin
            )),
            (false, false) => {
                if cases_of.is_none() {
                    report
                        .errors
                        .push(format!("label {label} ({}) has no case", b.origin));
                }
            }
        }
    }
    report
}

/// One antiquotation, as the author or the registry writes it (the registry's `lean` field
/// reduced to its first word, the `file:line` of the `mkAntiquot` call; the rest of it is a
/// remark such as `(applied :196)`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AntiquotRow {
    /// The native whose body applies `mkAntiquot`.
    pub native: String,
    /// `mkAntiquot`'s name (empty: an argument of the native).
    pub name: String,
    /// The kind (`Name.toString`).
    pub kind: String,
    /// `anonymous`.
    pub anonymous: bool,
    /// `isPseudoKind`.
    pub is_pseudo_kind: bool,
    /// `default` or `acceptLhs`.
    pub behavior: String,
    /// Whether the native's information contains the antiquotation's.
    pub in_info: bool,
    /// `file:line` of the `mkAntiquot` call.
    pub lean: String,
}

/// The spelling of a behaviour in `antiquots.tsv` (Lean's constructor names).
pub fn behavior_text(b: AntiquotBehavior) -> &'static str {
    match b {
        AntiquotBehavior::Default => "default",
        AntiquotBehavior::AcceptLhs => "acceptLhs",
    }
}

/// The row of a registry constant.
pub fn registry_row(native: &str, u: &AntiquotUse) -> AntiquotRow {
    AntiquotRow {
        native: native.to_owned(),
        name: u.name.to_owned(),
        kind: u.kind.to_owned(),
        anonymous: u.anonymous,
        is_pseudo_kind: u.is_pseudo_kind,
        behavior: behavior_text(u.behavior).to_owned(),
        in_info: u.in_info,
        lean: u
            .lean
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned(),
    }
}

/// The line of a row in `antiquots.tsv`; [`parse_antiquots`] reads it back.
pub fn antiquot_line(r: &AntiquotRow) -> String {
    [
        r.native.clone(),
        r.name.clone(),
        r.kind.clone(),
        r.anonymous.to_string(),
        r.is_pseudo_kind.to_string(),
        r.behavior.clone(),
        r.in_info.to_string(),
        r.lean.clone(),
    ]
    .join("\t")
}

fn boolean(origin: &str, column: &str, text: &str) -> Result<bool, String> {
    match text {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("{origin}: {column} {other:?} is not true or false")),
    }
}

/// Reads an `antiquots.tsv` text (an empty file has no row).
pub fn parse_antiquots(label: &str, text: &str) -> Result<Vec<AntiquotRow>, String> {
    rows(label, text, "native")
        .into_iter()
        .map(|(origin, fields)| {
            let [native, name, kind, anonymous, pseudo, behavior, in_info, lean] =
                fields.as_slice()
            else {
                return Err(format!(
                    "{origin}: {} fields, expected 8 (native name kind anonymous is_pseudo_kind \
                     behavior in_info Lean file:line)",
                    fields.len()
                ));
            };
            if !matches!(*behavior, "default" | "acceptLhs") {
                return Err(format!(
                    "{origin}: behavior {behavior:?} is not default or acceptLhs"
                ));
            }
            if native.is_empty() || kind.is_empty() || lean.is_empty() {
                return Err(format!("{origin}: empty native, kind or Lean line"));
            }
            Ok(AntiquotRow {
                native: (*native).to_owned(),
                name: (*name).to_owned(),
                kind: (*kind).to_owned(),
                anonymous: boolean(&origin, "anonymous", anonymous)?,
                is_pseudo_kind: boolean(&origin, "is_pseudo_kind", pseudo)?,
                behavior: (*behavior).to_owned(),
                in_info: boolean(&origin, "in_info", in_info)?,
                lean: (*lean).to_owned(),
            })
        })
        .collect()
}

/// Reads an author file of a step directory; `None` when it does not exist.
pub fn read_optional(dir: &Path, name: &str) -> Result<Option<String>, String> {
    let path = dir.join(name);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// What the antiquotation check found for a family.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AntiquotReport {
    /// Natives whose rows were compared and agree.
    pub agreed: Vec<String>,
    /// One side lists a native the other does not, and the native is `NotPorted`: not a
    /// failure yet (the track fills the registry when it ports the native), named.
    pub pending: Vec<String>,
    /// Every failure, one message each.
    pub errors: Vec<String>,
}

/// The antiquotation check of `family` over the union `author` of its step directories' rows.
///
/// The rule: per native, the author's rows and the registry's rows are compared as sorted
/// lists (identical rows from two step directories count once).
///
/// * Both sides list the native: any difference is a failure (named field by field).
/// * Only one side lists it: a failure when the native is `Ported` or `Partial`; when it is
///   `NotPorted`, a named pending entry. Why both directions are gated by the status: the
///   registry is filled by the track that ports the native (N4.2 point 2), so an author who
///   reads Lean before the port lists a use the registry does not have yet; and a family whose
///   authors work in several steps (`verso_quot`: AQ1, then AQ2) has natives in the registry
///   (S0b declared `inline` and `block`) that the later author has not listed yet. Once the
///   native is ported, its port and the author's reading must agree.
/// * A native the author lists that is not a native of the family is always a failure.
pub fn check_antiquots(family: &str, author: &[AntiquotRow]) -> AntiquotReport {
    match FAMILIES.iter().find(|f| f.name == family) {
        Some(fam) => check_antiquots_of(fam, author),
        None => AntiquotReport {
            errors: vec![format!("{family} is not a family of the registry")],
            ..AntiquotReport::default()
        },
    }
}

/// [`check_antiquots`] against a given family declaration (the registry's, or a test's).
pub fn check_antiquots_of(fam: &Family, author: &[AntiquotRow]) -> AntiquotReport {
    let family = fam.name;
    let mut report = AntiquotReport::default();
    let mut theirs: BTreeMap<&str, BTreeSet<AntiquotRow>> = BTreeMap::new();
    for row in author {
        theirs
            .entry(row.native.as_str())
            .or_default()
            .insert(row.clone());
    }
    for native in theirs.keys() {
        if !fam.natives.iter().any(|d| d.spec.name == *native) {
            report.errors.push(format!(
                "{ANTIQUOTS_FILE} lists {native}, which is not a native of the family {family}"
            ));
        }
    }
    for def in fam.natives {
        let ours: BTreeSet<AntiquotRow> = def
            .antiquots
            .iter()
            .map(|u| registry_row(def.spec.name, u))
            .collect();
        let author_rows = theirs.remove(def.spec.name).unwrap_or_default();
        if ours.is_empty() && author_rows.is_empty() {
            continue;
        }
        let ported = !matches!(def.func, NativeFunc::NotPorted);
        let name = def.spec.name;
        match (ours.is_empty(), author_rows.is_empty()) {
            (false, false) => {
                if ours == author_rows {
                    report.agreed.push(name.to_owned());
                } else {
                    let only_ours: Vec<String> =
                        ours.difference(&author_rows).map(antiquot_line).collect();
                    let only_author: Vec<String> =
                        author_rows.difference(&ours).map(antiquot_line).collect();
                    report.errors.push(format!(
                        "{name}: the registry and {ANTIQUOTS_FILE} differ\n  registry only: \
                         {only_ours:?}\n  author only:   {only_author:?}"
                    ));
                }
            }
            (true, false) => {
                let message = format!("{name}: author lists, registry has none");
                if ported {
                    report.errors.push(message);
                } else {
                    report.pending.push(message);
                }
            }
            (false, true) => {
                let message = format!("{name}: registry lists, author has none");
                if ported {
                    report.errors.push(message);
                } else {
                    report.pending.push(message);
                }
            }
            (true, true) => {}
        }
    }
    report
}
