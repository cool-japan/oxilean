//! The two sides of the term oracle: the records real Lean wrote (`<name>.terms.jsonl`, see
//! `tools/infoview-oracle/README.md`) and what OxiLean's info tree holds, in the same shape.

use oxilean_elab::frontend::FileElab;
use oxilean_elab::info_tree::{BinderOrigin, InfoData, InfoTree, RefTarget};
use serde_json::Value;
use std::path::PathBuf;

/// A byte range.
pub type Range = (usize, usize);

/// A binder: a local's (`local`) or a declared constant's (`const`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Binder {
    pub kind: String,
    pub name: String,
    pub range: Range,
    pub pattern: bool,
    pub in_tactic: bool,
    /// Lean's printed type (the oracle side only).
    pub ty: Option<String>,
}

/// The locals in scope at a written term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub range: Range,
    pub syntax: String,
    pub in_tactic: bool,
    pub locals: Vec<String>,
}

/// A reference to a local or to a constant of the file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ref {
    pub kind: String,
    pub name: String,
    pub range: Range,
    pub in_tactic: bool,
    pub def: Option<Range>,
}

/// One side's records of a fixture.
#[derive(Clone, Debug, Default)]
pub struct Records {
    pub binders: Vec<Binder>,
    pub scopes: Vec<Scope>,
    pub refs: Vec<Ref>,
    /// The byte ranges of the commands real Lean parsed (`decl` and `cmd` records of
    /// `<name>.steps.jsonl`): text outside all of them is text Lean's parser skipped after a
    /// parse error. Empty on OxiLean's side.
    pub commands: Vec<Range>,
}

/// The fixture directory.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/steps")
}

/// The fixtures that have term records, sorted.
pub fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures_dir())
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter_map(|p| {
                    let file = p.file_name()?.to_string_lossy().to_string();
                    file.strip_suffix(".terms.jsonl").map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The source of fixture `name`.
pub fn source(name: &str) -> String {
    let path = fixtures_dir().join(format!("{name}.lean"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn range(v: &Value) -> Range {
    let b = &v["byte"];
    (
        b[0].as_u64().unwrap_or_default() as usize,
        b[1].as_u64().unwrap_or_default() as usize,
    )
}

/// Real Lean's records of fixture `name`.
pub fn lean_records(name: &str) -> Records {
    let path = fixtures_dir().join(format!("{name}.terms.jsonl"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = Records::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{name}: {e}: {line}"));
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let in_tactic = v["in_tactic"].as_bool().unwrap_or(false);
        match v["rec"].as_str() {
            Some("binder") => out.binders.push(Binder {
                kind: s("kind"),
                name: s("name"),
                range: range(&v["range"]),
                pattern: v["pattern"].as_bool().unwrap_or(false),
                in_tactic,
                ty: v["type"].as_str().map(str::to_string),
            }),
            Some("scope") => out.scopes.push(Scope {
                range: range(&v["range"]),
                syntax: s("kind"),
                in_tactic,
                locals: v["locals"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default(),
            }),
            Some("ref") => out.refs.push(Ref {
                kind: s("kind"),
                name: if v["kind"] == "const" {
                    v["const"].as_str().unwrap_or_default().to_string()
                } else {
                    s("name")
                },
                range: range(&v["range"]),
                in_tactic,
                def: v["def"].is_object().then(|| range(&v["def"])),
            }),
            _ => {}
        }
    }
    let steps = fixtures_dir().join(format!("{name}.steps.jsonl"));
    for line in std::fs::read_to_string(&steps).unwrap_or_default().lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if matches!(v["rec"].as_str(), Some("decl") | Some("cmd")) && v["range"].is_object() {
            out.commands.push(range(&v["range"]));
        }
    }
    out
}

/// OxiLean's records of an elaborated file (elaborated with `FrontendOptions::term_info`).
pub fn oxilean_records(file: &FileElab) -> Records {
    let mut out = Records::default();
    for tree in &file.info_trees {
        collect(tree, false, &mut out);
    }
    // A local's reference is named by its text, as the oracle names it (`(h)` for the
    // parentheses around `h`).
    let src = file.positions.text();
    for r in out.refs.iter_mut().filter(|r| r.kind == "local") {
        if let Some(text) = src.get(r.range.0..r.range.1) {
            r.name = text.to_string();
        }
    }
    out.binders.sort();
    out.binders.dedup();
    out.refs.sort();
    out.refs.dedup();
    out
}

fn collect(tree: &InfoTree, in_tactic: bool, out: &mut Records) {
    match tree {
        InfoTree::Node { info, children } => {
            let mut inner_tactic = in_tactic;
            match &info.data {
                InfoData::TacticInfo { .. } => inner_tactic = true,
                InfoData::BinderInfo(b) => out.binders.push(Binder {
                    kind: if b.origin == BinderOrigin::Declaration {
                        "const".to_string()
                    } else {
                        "local".to_string()
                    },
                    name: b.name.to_string(),
                    range: info.stx_range,
                    pattern: b.pattern,
                    in_tactic,
                    ty: b.ty_text.clone().filter(|_| b.printers_agree),
                }),
                InfoData::TermInfo(t) => out.scopes.push(Scope {
                    range: info.stx_range,
                    syntax: t.form.to_string(),
                    in_tactic,
                    locals: t.lctx.iter().map(|e| e.name.to_string()).collect(),
                }),
                InfoData::NotElaborated(n) => out.scopes.push(Scope {
                    range: info.stx_range,
                    syntax: n.form.to_string(),
                    in_tactic,
                    locals: n.lctx.iter().map(|e| e.name.to_string()).collect(),
                }),
                InfoData::RefInfo(r) => {
                    let (kind, keep) = match &r.target {
                        RefTarget::Local { .. } => ("local", true),
                        // Like the oracle: only the constants of the file.
                        RefTarget::Const { def } => ("const", def.is_some()),
                    };
                    if keep {
                        out.refs.push(Ref {
                            kind: kind.to_string(),
                            name: r.name.to_string(),
                            range: info.stx_range,
                            in_tactic,
                            def: r.target.def(),
                        });
                    }
                }
                _ => {}
            }
            for c in children {
                collect(c, inner_tactic, out);
            }
        }
        InfoTree::Context { children, .. } => {
            for c in children {
                collect(c, in_tactic, out);
            }
        }
        InfoTree::Hole { .. } => {}
    }
}

/// The innermost not-elaborated node of `file` holding `range`, as `(form, cause)`.
pub fn not_elaborated_at(file: &FileElab, range: Range) -> Option<(String, String)> {
    fn go(tree: &InfoTree, range: Range, best: &mut Option<(usize, String, String)>) {
        match tree {
            InfoTree::Node { info, children } => {
                let r = info.stx_range;
                if r.0 <= range.0 && range.1 <= r.1 {
                    if let InfoData::NotElaborated(n) = &info.data {
                        let len = r.1 - r.0;
                        if best.as_ref().is_none_or(|b| len <= b.0) {
                            *best = Some((len, n.form.to_string(), n.cause.clone()));
                        }
                    }
                }
                for c in children {
                    go(c, range, best);
                }
            }
            InfoTree::Context { children, .. } => {
                for c in children {
                    go(c, range, best);
                }
            }
            InfoTree::Hole { .. } => {}
        }
    }
    let mut best = None;
    for t in &file.info_trees {
        go(t, range, &mut best);
    }
    best.map(|(_, f, c)| (f, c))
}

/// Whether a term node of `file` of the surface form `form` holds `range`.
pub fn inside_form(file: &FileElab, range: Range, form: &str) -> bool {
    fn go(tree: &InfoTree, range: Range, form: &str) -> bool {
        match tree {
            InfoTree::Node { info, children } => {
                let r = info.stx_range;
                (r.0 <= range.0 && range.1 <= r.1 && info.data.term_form() == Some(form))
                    || children.iter().any(|c| go(c, range, form))
            }
            InfoTree::Context { children, .. } => children.iter().any(|c| go(c, range, form)),
            InfoTree::Hole { .. } => false,
        }
    }
    file.info_trees.iter().any(|t| go(t, range, form))
}
