//! Comparing OxiLean's term records with real Lean's, element by element.
//!
//! Every element of the oracle (a binder, the locals in scope at a written term, a reference)
//! gets one outcome: `match`, `mismatch: …` (OxiLean has the element and records something
//! else), or a named reason why OxiLean has no such element (`not elaborated: <cause>` when the
//! elaborator stopped at or before it, `no command: …` when OxiLean did not parse the command, …).
//! Elements OxiLean records that the oracle does not have are counted as `extra`.

use super::model::{inside_form, not_elaborated_at, Range, Records};
use oxilean_elab::frontend::{DeclStatus, FileElab, Severity};
use std::collections::BTreeMap;

/// Outcome counts: (fixture, element, outcome) → count.
pub type Report = BTreeMap<(String, &'static str, String), usize>;

/// Why OxiLean has no element at `range`.
fn missing_reason(file: &FileElab, range: Range, in_tactic: bool, syntax: &str) -> String {
    let decl = file
        .decls
        .iter()
        .enumerate()
        .find(|(_, d)| d.bytes.start <= range.0 && range.1 <= d.bytes.end);
    let Some((index, decl)) = decl else {
        return "no command: OxiLean's parser did not parse it".to_string();
    };
    if let Some((form, cause)) = not_elaborated_at(file, range) {
        return format!("not elaborated: {} ({form})", short(&cause));
    }
    // A binder of a group `(a b : T)` whose type was not elaborated: OxiLean elaborates the
    // group's type before it binds the first name, so a later name is never reached.
    if let Some(ty_at) = group_type_start(file.positions.text(), range.1) {
        if let Some((form, cause)) = not_elaborated_at(file, (ty_at, ty_at + 1)) {
            return format!(
                "not elaborated: the binder group's type ({}, {form})",
                short(&cause)
            );
        }
    }
    // The command's first error: an element at or after it was never elaborated (an element
    // before it was, and must be there).
    let first_error = file
        .diagnostics
        .iter()
        .filter(|d| d.decl == Some(index) && d.severity == Severity::Error)
        .min_by_key(|d| d.bytes.start);
    if decl.status == DeclStatus::NoDeclaration {
        return "no declaration (command)".to_string();
    }
    // The declared name of a declaration OxiLean did not add (its statement failed): it
    // declares nothing, as Lean does not for a statement that fails (gk11 `u1`).
    let at_name = decl
        .name_bytes
        .is_some_and(|b| (b.start, b.end) == (range.0, range.1));
    if at_name && decl.kernel_name.is_none() {
        if let Some(e) = first_error {
            return format!("not declared: its statement failed ({})", short(&e.message));
        }
    }

    match first_error {
        Some(e) if e.bytes.start <= range.0 => {
            return format!(
                "not elaborated: not reached, the command failed ({})",
                short(&e.message)
            );
        }
        None if !matches!(
            decl.status,
            DeclStatus::Checked | DeclStatus::Elaborated | DeclStatus::Admitted(_)
        ) =>
        {
            return "not elaborated: not reached, the command failed".to_string();
        }
        _ => {}
    }
    if matches!(
        decl.surface,
        oxilean_parse::Decl::Structure { .. } | oxilean_parse::Decl::ClassDecl { .. }
    ) {
        return "structure: its fields are not elaborated (structures are not inductive types yet)"
            .to_string();
    }
    if inside_form(file, range, "do") {
        return "do block: not elaborated (no `do` elaboration)".to_string();
    }
    if inside_form(file, range, "calc") {
        return "calc: the step relations are not elaborated (only the step proofs)".to_string();
    }
    if in_tactic {
        if syntax == "Lean.Parser.Term.syntheticHole" {
            return "in a tactic: a `?_` hole is made by the tactic, not elaborated".to_string();
        }
        if syntax.starts_with("Lean.Parser.Tactic.rcasesPat") {
            return "in a tactic: an rcases pattern is not a term in OxiLean".to_string();
        }
        // A name `cases` / `rcases` / `obtain` / `induction` reads itself: the target after the
        // tactic name,
        // or the constructor name of an alternative (`| inl hp =>`).
        let src = file.positions.text();
        let line_start = src[..range.0].rfind('\n').map_or(0, |i| i + 1);
        let before = src[line_start..range.0].trim_start();
        let tactic_target = ["cases ", "rcases ", "obtain ", "induction "]
            .iter()
            .any(|t| before.starts_with(t));
        let alternative = before == "| ";
        if (syntax.is_empty() || syntax == "ident") && (tactic_target || alternative) {
            return "in a tactic: a name the tactic reads itself (`cases`/`rcases`/`obtain`/`induction` \
                    target or alternative), not elaborated"
                .to_string();
        }
    }
    "missing".to_string()
}

/// The byte where the type of the binder group starts, when byte `after` ends a name of a
/// group `(a b : T)` (only names and spaces up to the `:`).
fn group_type_start(src: &str, after: usize) -> Option<usize> {
    let rest = src.get(after..)?;
    let colon = rest.find(':')?;
    let names = &rest[..colon];
    if names.is_empty()
        || !names
            .chars()
            .all(|c| c == ' ' || c.is_alphanumeric() || c == '_' || c == '\'')
        || rest[colon..].starts_with(":=")
    {
        return None;
    }
    let ty = &rest[colon + 1..];
    Some(after + colon + 1 + (ty.len() - ty.trim_start().len()))
}

/// Whether `ours` is `lean` with every `⋯` of `lean` (a proof Lean's printer elides,
/// `pp.proofs false`) standing for one argument of `ours`: an atom or a parenthesized term.
/// A stated difference of OxiLean's printer (it prints proofs inside types in full), never a
/// different type.
pub fn elides_proofs_of(lean: &str, ours: &str) -> bool {
    if !lean.contains('⋯') {
        return false;
    }
    let (l, o): (Vec<char>, Vec<char>) = (lean.chars().collect(), ours.chars().collect());
    let (mut i, mut j) = (0, 0);
    while i < l.len() {
        if l[i] == '⋯' {
            if j >= o.len() {
                return false;
            }
            if o[j] == '(' {
                let mut depth = 0usize;
                loop {
                    match o.get(j) {
                        Some('(') => depth += 1,
                        Some(')') => {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        Some(_) => {}
                        None => return false,
                    }
                    j += 1;
                }
            } else {
                let start = j;
                while j < o.len() && !o[j].is_whitespace() && !"()".contains(o[j]) {
                    j += 1;
                }
                if j == start {
                    return false;
                }
            }
            i += 1;
        } else if o.get(j) == Some(&l[i]) {
            i += 1;
            j += 1;
        } else {
            return false;
        }
    }
    j == o.len()
}

/// A cause without its details (names, positions), so that counts group by kind.
fn short(cause: &str) -> String {
    let cause = cause.lines().next().unwrap_or_default();
    let cut = cause
        .find(" at line ")
        .or_else(|| cause.find(", candidates"))
        .unwrap_or(cause.len());
    cause[..cut].chars().take(90).collect()
}

/// Adds the outcomes of fixture `name` to `report`.
pub fn compare(name: &str, lean: &Records, ox: &Records, file: &FileElab, report: &mut Report) {
    let mut add = |what: &'static str, outcome: String| {
        *report.entry((name.to_string(), what, outcome)).or_insert(0) += 1;
    };
    for b in &lean.binders {
        let same = ox
            .binders
            .iter()
            .find(|o| o.kind == b.kind && o.range == b.range);
        let outcome = match same {
            Some(o) if b.kind == "const" || (o.name == b.name && o.pattern == b.pattern) => {
                match (&b.ty, &o.ty) {
                    (Some(lt), Some(ot)) if lt != ot && elides_proofs_of(lt, ot) => {
                        "printer: Lean elides a proof as `⋯` (`pp.proofs`), OxiLean prints it"
                            .to_string()
                    }
                    (Some(lt), Some(ot)) if lt != ot => format!("mismatch: type {ot} vs {lt}"),
                    _ => "match".to_string(),
                }
            }
            Some(o) => format!(
                "mismatch: {}{} vs {}{}",
                o.name,
                if o.pattern { " (pattern)" } else { "" },
                b.name,
                if b.pattern { " (pattern)" } else { "" }
            ),
            None => match missing_reason(file, b.range, b.in_tactic, "") {
                r if r == "missing" => format!("missing: {} {:?}", b.name, b.range),
                r => r,
            },
        };
        add("binder", outcome);
    }
    for o in &ox.binders {
        if !lean
            .binders
            .iter()
            .any(|b| b.kind == o.kind && b.range == o.range)
        {
            add("binder", extra_outcome(lean, o.range, &o.kind, &o.name));
        }
    }
    for s in &lean.scopes {
        let at: Vec<_> = ox.scopes.iter().filter(|o| o.range == s.range).collect();
        let outcome = if at.iter().any(|o| o.locals == s.locals) {
            "match".to_string()
        } else if let Some(o) = at.first() {
            match not_elaborated_at(file, s.range) {
                Some((form, cause)) => {
                    format!("not elaborated: {} ({form}), locals differ", short(&cause))
                }
                None => format!(
                    "mismatch: [{}] vs [{}] at {:?}",
                    o.locals.join(" "),
                    s.locals.join(" "),
                    s.range
                ),
            }
        } else {
            match missing_reason(file, s.range, s.in_tactic, &s.syntax) {
                r if r == "missing" => format!("missing: {} {:?}", s.syntax, s.range),
                r => r,
            }
        };
        add("scope", outcome);
    }
    for r in &lean.refs {
        let same = ox
            .refs
            .iter()
            .find(|o| o.kind == r.kind && o.range == r.range);
        let outcome = match same {
            Some(o) if o.name == r.name && o.def == r.def => "match".to_string(),
            Some(o) => format!("mismatch: {} {:?} vs {} {:?}", o.name, o.def, r.name, r.def),
            None => match missing_reason(file, r.range, r.in_tactic, "") {
                m if m == "missing" => format!("missing: {} {:?}", r.name, r.range),
                m => m,
            },
        };
        add("ref", outcome);
    }
    for o in &ox.refs {
        if !lean
            .refs
            .iter()
            .any(|r| r.kind == o.kind && r.range == o.range)
        {
            add("ref", extra_outcome(lean, o.range, &o.kind, &o.name));
        }
    }
}

/// The outcome of an element OxiLean records and real Lean does not: `extra`, unless it lies
/// in text real Lean's parser skipped (outside every command Lean parsed: after a parse error
/// such as `tabs are not allowed`, which OxiLean's parser does not report), a parser gap.
fn extra_outcome(lean: &Records, range: Range, kind: &str, name: &str) -> String {
    let parsed = lean.commands.is_empty()
        || lean
            .commands
            .iter()
            .any(|c| c.0 <= range.0 && range.1 <= c.1);
    if parsed {
        format!("extra: {kind} {name}")
    } else {
        "parser gap: in text real Lean's parser skipped after a parse error".to_string()
    }
}

/// The report as text, one line per (fixture, element, outcome).
pub fn report_text(report: &Report) -> String {
    let mut out = String::new();
    for ((fixture, what, outcome), n) in report {
        out.push_str(&format!("{fixture}\t{what}\t{n}\t{outcome}\n"));
    }
    out
}
