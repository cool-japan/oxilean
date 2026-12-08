//! Real Lean's records of a step fixture (`*.steps.jsonl`): the goals its infoview shows at a
//! byte offset, as pretty strings (the `$/lean/plainGoal` goals), and an independent byte →
//! LSP (UTF-16) position conversion.

use serde_json::Value;

/// A step record (the parts the gate needs).
#[derive(Clone, Debug)]
pub struct OracleStep {
    /// The declaration's name.
    pub decl: Option<String>,
    /// Pretty goals before the step.
    pub goals_before: Vec<String>,
    /// Pretty goals after the step.
    pub goals_after: Vec<String>,
    /// Byte intervals where the infoview shows `goals_before`.
    pub cursor_before: Vec<(usize, usize)>,
    /// Byte intervals where the infoview shows `goals_after`.
    pub cursor_after: Vec<(usize, usize)>,
}

/// The step records of one fixture.
#[derive(Clone, Debug, Default)]
pub struct Oracle {
    /// The steps, in record order.
    pub steps: Vec<OracleStep>,
}

fn pair(v: &Value) -> (usize, usize) {
    (
        v[0].as_u64().unwrap_or(0) as usize,
        v[1].as_u64().unwrap_or(0) as usize,
    )
}

fn pretty_goals(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|g| g["pretty"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn intervals(v: &Value) -> Vec<(usize, usize)> {
    v.as_array()
        .map(|a| a.iter().map(pair).collect())
        .unwrap_or_default()
}

/// The records of fixture `name`.
pub fn oracle(name: &str) -> Oracle {
    let path = super::harness::fixtures_dir().join(format!("{name}.steps.jsonl"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = Oracle::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value =
            serde_json::from_str(line).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if v["rec"] == "step" {
            out.steps.push(OracleStep {
                decl: v["decl"].as_str().map(str::to_string),
                goals_before: pretty_goals(&v["goals_before"]),
                goals_after: pretty_goals(&v["goals_after"]),
                cursor_before: intervals(&v["cursor_before"]),
                cursor_after: intervals(&v["cursor_after"]),
            });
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
    /// The goals real Lean's infoview shows at byte `p` (`None`: no step there), in step order.
    pub fn goals_at(&self, p: usize) -> Option<Vec<String>> {
        let mut out = Vec::new();
        let mut any = false;
        for s in &self.steps {
            if holds(&s.cursor_before, p) {
                any = true;
                out.extend(s.goals_before.iter().cloned());
            }
            if holds(&s.cursor_after, p) {
                any = true;
                out.extend(s.goals_after.iter().cloned());
            }
        }
        any.then_some(out)
    }

    /// The declaration of the first step whose cursor intervals hold byte `p`.
    pub fn decl_at(&self, p: usize) -> Option<&str> {
        self.steps
            .iter()
            .find(|s| holds(&s.cursor_before, p) || holds(&s.cursor_after, p))
            .and_then(|s| s.decl.as_deref())
    }
}

/// The LSP position (0-based line, UTF-16 column) of byte `p` of `src`.
pub fn lsp_position(src: &str, p: usize) -> (u32, u32) {
    let before = &src[..p];
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let character = before[start..].encode_utf16().count() as u32;
    (line, character)
}

/// The byte offset of the `nth` (0-based) occurrence of `needle` in `src`.
pub fn find(src: &str, needle: &str, nth: usize) -> usize {
    src.match_indices(needle)
        .nth(nth)
        .map(|(i, _)| i)
        .unwrap_or_else(|| panic!("{needle:?} #{nth} not in the source"))
}
