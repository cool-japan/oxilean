//! Shared helpers of the integration tests: the T1 fixtures (`oxilean-elab`'s
//! `tests/fixtures/steps/`, real Lean's records next to each source), their elaboration, and the
//! oracle's cursor intervals.

#![allow(dead_code)]

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use serde_json::Value;
use std::path::PathBuf;

/// The fixture directory of the step oracle.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oxilean-elab/tests/fixtures/steps")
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
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The frontend options of the tests: the defaults without timing (so that snapshots are
/// deterministic), with term information on (as a session elaborates: the data-flow slot is
/// built from it).
pub fn options() -> FrontendOptions {
    let mut options = FrontendOptions::default();
    options.timing = false;
    options.term_info = true;
    options
}

/// `src` elaborated in a fresh prelude environment.
pub fn elaborate(src: &str) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    elaborate_source(src, &mut env, &options())
}

/// A goal as compared at a cursor: case tag and hypothesis names.
pub type ShownGoal = (Option<String>, Vec<String>);

/// A step record of the oracle (the parts the cursor gate needs).
#[derive(Clone, Debug)]
pub struct OracleStep {
    pub id: usize,
    pub cmd: usize,
    pub goals_before: Vec<ShownGoal>,
    pub goals_after: Vec<ShownGoal>,
    pub cursor_before: Vec<(usize, usize)>,
    pub cursor_after: Vec<(usize, usize)>,
}

/// A declaration record of the oracle.
#[derive(Clone, Debug)]
pub struct OracleDecl {
    pub cmd: usize,
    pub name: Option<String>,
    pub bytes: (usize, usize),
}

/// The records of one fixture.
#[derive(Clone, Debug, Default)]
pub struct Oracle {
    pub size: usize,
    pub decls: Vec<OracleDecl>,
    pub steps: Vec<OracleStep>,
}

fn pair(v: &Value) -> (usize, usize) {
    (
        v[0].as_u64().unwrap_or(0) as usize,
        v[1].as_u64().unwrap_or(0) as usize,
    )
}

fn shown_goals(v: &Value) -> Vec<ShownGoal> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|g| {
                    (
                        g["user_name"].as_str().map(str::to_string),
                        g["hyp_names"]
                            .as_array()
                            .map(|n| {
                                n.iter()
                                    .filter_map(|x| x.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn intervals(v: &Value) -> Vec<(usize, usize)> {
    v.as_array()
        .map(|a| a.iter().map(pair).collect())
        .unwrap_or_default()
}

/// The oracle records of fixture `name`.
pub fn oracle(name: &str) -> Oracle {
    let path = fixtures_dir().join(format!("{name}.steps.jsonl"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = Oracle::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value =
            serde_json::from_str(line).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        match v["rec"].as_str().unwrap_or_default() {
            "file" => out.size = v["bytes"].as_u64().unwrap_or(0) as usize,
            "decl" => out.decls.push(OracleDecl {
                cmd: v["cmd"].as_u64().unwrap_or(0) as usize,
                name: v["name"].as_str().map(str::to_string),
                bytes: pair(&v["range"]["byte"]),
            }),
            "step" => out.steps.push(OracleStep {
                id: v["id"].as_u64().unwrap_or(0) as usize,
                cmd: v["cmd"].as_u64().unwrap_or(0) as usize,
                goals_before: shown_goals(&v["goals_before"]),
                goals_after: shown_goals(&v["goals_after"]),
                cursor_before: intervals(&v["cursor_before"]),
                cursor_after: intervals(&v["cursor_after"]),
            }),
            _ => {}
        }
    }
    out
}

fn holds(intervals: &[(usize, usize)], p: usize) -> bool {
    intervals
        .iter()
        .any(|&(x, y)| (x <= p && p < y) || (x == y && p == x))
}

impl Oracle {
    /// The goals real Lean's infoview shows at byte `p`: the goals of every step whose cursor
    /// interval holds `p`, in step order.
    pub fn goals_at(&self, p: usize) -> Vec<ShownGoal> {
        let mut out = Vec::new();
        for s in &self.steps {
            if holds(&s.cursor_before, p) {
                out.extend(s.goals_before.iter().cloned());
            }
            if holds(&s.cursor_after, p) {
                out.extend(s.goals_after.iter().cloned());
            }
        }
        out
    }

    /// The label of a declaration as the step gate's pins name it.
    pub fn label(decl: &OracleDecl) -> String {
        decl.name
            .clone()
            .unwrap_or_else(|| format!("<example cmd {}>", decl.cmd))
    }
}

/// The byte offset of the `nth` (0-based) occurrence of `needle` in `src`.
pub fn find(src: &str, needle: &str, nth: usize) -> usize {
    src.match_indices(needle)
        .nth(nth)
        .map(|(i, _)| i)
        .unwrap_or_else(|| panic!("{needle:?} #{nth} not in the source"))
}
