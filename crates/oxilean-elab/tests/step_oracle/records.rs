//! The oracle records (`tests/fixtures/steps/*.steps.jsonl`, written by real Lean through
//! `tools/infoview-oracle/Recorder.lean`), read into plain structs.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// A goal as Lean's infoview showed it.
#[derive(Clone, Debug)]
pub struct LeanGoal {
    pub user_name: Option<String>,
    pub hyp_names: Vec<String>,
    pub target: String,
}

/// A `TacticInfo` node.
#[derive(Clone, Debug)]
pub struct LeanStep {
    pub id: usize,
    /// The syntax kind of the node (`Lean.Parser.Tactic.intro`, `by`, `null`, …).
    pub kind: String,
    /// Whether the node's range is from the source (Lean's `canonicalOnly` positions).
    pub canonical: bool,
    /// The byte range, when the node has one.
    pub range: Option<(usize, usize)>,
    pub goals_before: Vec<LeanGoal>,
    pub goals_after: Vec<LeanGoal>,
}

/// A written tactic.
#[derive(Clone, Debug)]
pub struct LeanTactic {
    pub cmd: usize,
    pub path: Vec<usize>,
    pub text: String,
    pub bytes: (usize, usize),
    pub runs: Vec<usize>,
    pub error: bool,
}

/// A declaration.
#[derive(Clone, Debug)]
pub struct LeanDecl {
    pub cmd: usize,
    pub name: Option<String>,
    pub bytes: (usize, usize),
    /// The selection range (the name as written, or the keyword of an `example`).
    pub selection: Option<(usize, usize)>,
}

/// A message.
#[derive(Clone, Debug)]
pub struct LeanMsg {
    pub severity: String,
    pub bytes: (usize, usize),
    pub tactic: Option<usize>,
    pub unsolved_goals: bool,
    /// Lean's text of the message (read by the verdict gates, `r3e_acceptance.rs` and
    /// `no_false_accusation.rs`; the step oracle compares no message text).
    #[allow(dead_code)]
    pub text: String,
}

/// The records of one fixture.
#[derive(Clone, Debug, Default)]
pub struct Records {
    pub decls: Vec<LeanDecl>,
    pub tactics: Vec<LeanTactic>,
    pub steps: Vec<LeanStep>,
    pub msgs: Vec<LeanMsg>,
}

impl Records {
    /// The step with record id `id`.
    pub fn step(&self, id: usize) -> Option<&LeanStep> {
        self.steps.iter().find(|s| s.id == id)
    }
}

fn bytes(v: &Value) -> (usize, usize) {
    let b = &v["range"]["byte"];
    (
        b[0].as_u64().unwrap_or(0) as usize,
        b[1].as_u64().unwrap_or(0) as usize,
    )
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn usizes(v: &Value) -> Vec<usize> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_u64().map(|n| n as usize))
                .collect()
        })
        .unwrap_or_default()
}

fn goals(v: &Value) -> Vec<LeanGoal> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|g| LeanGoal {
                    user_name: g["user_name"].as_str().map(str::to_string),
                    hyp_names: strings(&g["hyp_names"]),
                    target: g["target"].as_str().unwrap_or_default().to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The fixture directory.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/steps")
}

/// The fixture names (`s01_term_fun`, …), sorted.
pub fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures_dir())
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "lean"))
                .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The source of fixture `name`.
pub fn source(name: &str) -> String {
    let path = fixtures_dir().join(format!("{name}.lean"));
    match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => panic!("cannot read {}: {e}", path.display()),
    }
}

/// The records of fixture `name`.
pub fn load(name: &str) -> Records {
    let path: PathBuf = fixtures_dir().join(format!("{name}.steps.jsonl"));
    load_path(&path)
}

fn load_path(path: &Path) -> Records {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => panic!("cannot read {}: {e}", path.display()),
    };
    let mut out = Records::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => panic!("{}: bad record: {e}", path.display()),
        };
        match v["rec"].as_str().unwrap_or_default() {
            "decl" => out.decls.push(LeanDecl {
                cmd: v["cmd"].as_u64().unwrap_or(0) as usize,
                name: v["name"].as_str().map(str::to_string),
                bytes: bytes(&v),
                selection: v["selection"]["byte"].as_array().map(|_| {
                    let b = &v["selection"]["byte"];
                    (
                        b[0].as_u64().unwrap_or(0) as usize,
                        b[1].as_u64().unwrap_or(0) as usize,
                    )
                }),
            }),
            "tactic" => out.tactics.push(LeanTactic {
                cmd: v["cmd"].as_u64().unwrap_or(0) as usize,
                path: usizes(&v["path"]),
                text: v["text"].as_str().unwrap_or_default().to_string(),
                bytes: bytes(&v),
                runs: usizes(&v["runs"]),
                error: v["error"].as_bool().unwrap_or(false),
            }),
            "step" => out.steps.push(LeanStep {
                id: v["id"].as_u64().unwrap_or(0) as usize,
                kind: v["kind"].as_str().unwrap_or_default().to_string(),
                canonical: v["canonical"].as_bool().unwrap_or(false),
                range: v["range"]["byte"].as_array().map(|_| bytes(&v)),
                goals_before: goals(&v["goals_before"]),
                goals_after: goals(&v["goals_after"]),
            }),
            "msg" => out.msgs.push(LeanMsg {
                severity: v["severity"].as_str().unwrap_or_default().to_string(),
                bytes: bytes(&v),
                tactic: v["tactic"].as_u64().map(|n| n as usize),
                unsolved_goals: v["unsolved_goals"].as_bool().unwrap_or(false),
                text: v["text"].as_str().unwrap_or_default().to_string(),
            }),
            _ => {}
        }
    }
    out
}
