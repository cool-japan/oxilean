//! `oxilean/plainGoal` at every character position of every step fixture against real Lean's
//! infoview (GK-B02, GK-T03), and the tactic hover against plainGoal (GK-m05).
//!
//! At each position the gate asks the server for plainGoal and compares the answer with the goals
//! real Lean's infoview shows there (the recorder's cursor intervals and pretty goals in
//! `NAME.steps.jsonl`). A position is
//!
//! - **equal**: both show the same goals (or both `no goals`);
//! - **differ**: both show goals, the texts differ;
//! - **lean_only**: Lean shows goals, OxiLean answers `null`;
//! - **oxi_only**: OxiLean shows goals, Lean shows none (a false display unless explained);
//! - or neither shows goals (not counted).
//!
//! Every position that is not equal is put in a **class**: its fixture, its declaration (Lean's
//! step there, else OxiLean's declaration at the cursor), the kind above and a cause read from
//! OxiLean's own state at the cursor (an independent elaboration of the same text): the
//! declaration is untraced and why, no step is selected, the position lies after an
//! unsupported or failed step (named), or before any such step. `plain_goal_pins.tsv` pins the
//! count of every class and of the equal positions per fixture; the gate fails when a class
//! grows, a new class appears, or a count falls (lower the pin then: the pins stay exact). A
//! class of the kind `oxi_only`, and every class before any unsupported or failed step, carries
//! a note that names what it is; the gate refuses such a row without one.
//!
//! `OXILEAN_GATE_PIN_DUMP=1` writes the measured table (`plain_goal_pins.measured.tsv`) and
//! every counted position (`plain_goal_positions.tsv`) below the system temp directory.

use super::harness::{fixture, fixture_uri, fixtures_dir, Editor};
use super::oracle::{lsp_position, oracle};
use crate::lsp::server::ServerOptions;
use oxilean_infoview::protocol::{Position as InfoPosition, ProofState, Snapshot};
use oxilean_infoview::session::{FileSession, SessionOptions};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The pinned classes: `fixture \t decl \t kind \t cause \t count \t note`.
const PINS: &str = include_str!("plain_goal_pins.tsv");

/// The fixtures of the fast checks of the planted faults.
const FAULT_FIXTURES: &[&str] = &["s03_intro_exact_apply", "s09_unicode", "s10_fail_mid"];

type Key = (String, String, String, String);

/// What the gate measured: the count of every class (equal positions under decl `*`).
#[derive(Default)]
struct Measured {
    counts: BTreeMap<Key, usize>,
    positions: Vec<String>,
}

fn plain_options() -> ServerOptions {
    ServerOptions::default()
}

/// Every step fixture with its source (sorted by name).
fn all_fixtures() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures_dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let stem = name.strip_suffix(".steps.jsonl")?.to_string();
                    fixtures_dir()
                        .join(format!("{stem}.lean"))
                        .exists()
                        .then_some(stem)
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The session options of the server's elaborations (term information on).
fn session_options() -> SessionOptions {
    let mut options = SessionOptions::default();
    options.frontend.term_info = true;
    options
}

fn start_byte(r: &oxilean_infoview::protocol::Range) -> usize {
    r.start.byte.unwrap_or(usize::MAX)
}

/// The cause of a position that is not equal, from OxiLean's snapshot there.
fn cause_of(snapshot: &Snapshot, p: usize) -> String {
    let Some(block) = snapshot.block.as_ref() else {
        return "no declaration at the cursor".to_string();
    };
    let status = serde_json::to_value(block.status)
        .ok()
        .and_then(|v| v["status"].as_str().map(str::to_string))
        .unwrap_or_default();
    match &block.proof {
        ProofState::Untraced { reason } => {
            let reason = serde_json::to_value(reason)
                .ok()
                .and_then(|v| v["reason"].as_str().map(str::to_string))
                .unwrap_or_default();
            format!("untraced ({status}): {reason}")
        }
        ProofState::Traced { dag, current } => {
            let stop = dag
                .nodes
                .iter()
                .filter(|n| n.unsupported.is_some() || n.error.as_ref().is_some_and(|e| e.reported))
                .filter(|n| start_byte(&n.range) <= p)
                .min_by_key(|n| start_byte(&n.range));
            let place = match stop {
                Some(n) if n.unsupported.is_some() => {
                    format!("after the unsupported step `{}`", n.name)
                }
                Some(n) => format!("after the failed step `{}`", n.name),
                None => "before any unsupported or failed step".to_string(),
            };
            if current.node.is_none() {
                format!("traced, no step selected, {place}")
            } else {
                place
            }
        }
        _ => "unknown proof state".to_string(),
    }
}

/// The goals of a plainGoal answer (`None` for `null`), checking `rendered` against them.
fn answer_goals(got: &Value) -> Option<(Vec<String>, bool)> {
    if got.is_null() {
        return None;
    }
    let goals: Vec<String> = got["goals"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|g| g.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let rendered = crate::lsp::infoview::goals::render_goals(&goals);
    let rendered_ok = got["rendered"].as_str() == Some(rendered.as_str());
    Some((goals, rendered_ok))
}

/// Measures every position of `names`.
fn measure(
    names: &[&str],
    options: ServerOptions,
    trace_fault: Option<oxilean_elab::tactic::trace::TraceFault>,
) -> Result<Measured, String> {
    let mut out = Measured::default();
    for name in names {
        let src = fixture(name);
        let uri = fixture_uri(name);
        let oracle = oracle(name);
        // One server per fixture keeps the editor's message list short.
        let mut editor = Editor::start_with_trace_fault(options.clone(), trace_fault);
        editor.open(&uri, &src);
        let session = match trace_fault {
            Some(fault) => oxilean_elab::tactic::trace::with_fault(fault, || {
                FileSession::from_source(uri.clone(), src.clone(), session_options())
            }),
            None => FileSession::from_source(uri.clone(), src.clone(), session_options()),
        };
        let (mut line, mut character) = (0u32, 0u32);
        for (p, ch) in src.char_indices() {
            debug_assert_eq!(lsp_position(&src, p), (line, character));
            let want = oracle.goals_at(p);
            let got = editor
                .call(
                    "oxilean/plainGoal",
                    json!({"textDocument": {"uri": uri},
                           "position": {"line": line, "character": character}}),
                )
                .ok_or_else(|| format!("{name}@{line}:{character}: plainGoal not answered"))?;
            let have = answer_goals(&got);
            let kind = match (&want, &have) {
                (None, None) => None,
                (None, Some(_)) => Some("oxi_only"),
                (Some(_), None) => Some("lean_only"),
                (Some(w), Some((g, rendered_ok))) if w == g && *rendered_ok => Some("equal"),
                // "no goals" where Lean shows goals: a false success, never a pinnable class.
                (Some(w), Some((g, _))) if g.is_empty() && !w.is_empty() => Some(FALSE_NO_GOALS),
                (Some(_), Some(_)) => Some("differ"),
            };
            if let Some(kind) = kind {
                if kind == "equal" {
                    *out.counts
                        .entry((name.to_string(), "*".into(), kind.into(), "-".into()))
                        .or_insert(0) += 1;
                } else {
                    let snapshot = session.snapshot(InfoPosition::new(line, character, Some(p)));
                    let decl = oracle
                        .decl_at(p)
                        .map(str::to_string)
                        .or_else(|| snapshot.block.as_ref().and_then(|b| b.name.clone()))
                        .unwrap_or_else(|| "-".to_string());
                    let cause = cause_of(&snapshot, p);
                    out.positions.push(format!(
                        "{name}\t{}:{character}\t{p}\t{decl}\t{kind}\t{cause}\t{}\t{}",
                        line + 1,
                        want.as_ref()
                            .map(|w| w.join(" ||| ").replace('\n', " ⏎ "))
                            .unwrap_or_else(|| "null".into()),
                        have.as_ref()
                            .map(|(g, _)| g.join(" ||| ").replace('\n', " ⏎ "))
                            .unwrap_or_else(|| "null".into()),
                    ));
                    *out.counts
                        .entry((name.to_string(), decl, kind.into(), cause))
                        .or_insert(0) += 1;
                }
            }
            if ch == '\n' {
                line += 1;
                character = 0;
            } else {
                character += ch.len_utf16() as u32;
            }
        }
        editor.finish()?;
    }
    Ok(out)
}

/// The kind of a position where OxiLean answers "no goals" and Lean shows goals: a false
/// success. It is never pinned: [`problems`] reports every such position, whatever the pins say.
const FALSE_NO_GOALS: &str = "false_no_goals";

/// The pins: class → (count, note).
fn pins() -> BTreeMap<Key, (usize, String)> {
    let mut out = BTreeMap::new();
    for (i, row) in PINS.lines().enumerate() {
        if row.trim().is_empty() || row.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = row.split('\t').collect();
        assert!(
            cols.len() == 6,
            "plain_goal_pins.tsv line {}: 6 columns expected: {row:?}",
            i + 1
        );
        let count = cols[4]
            .parse::<usize>()
            .unwrap_or_else(|e| panic!("plain_goal_pins.tsv line {}: {e}", i + 1));
        let key = (
            cols[0].to_string(),
            cols[1].to_string(),
            cols[2].to_string(),
            cols[3].to_string(),
        );
        assert!(
            out.insert(key, (count, cols[5].to_string())).is_none(),
            "plain_goal_pins.tsv line {}: class pinned twice",
            i + 1
        );
    }
    out
}

/// Whether a class must name what it is (`oxi_only`, or not equal before any unsupported or
/// failed step).
fn needs_note(key: &Key) -> bool {
    key.2 == "oxi_only" || (key.2 != "equal" && key.3.contains("before any unsupported"))
}

/// The differences between the measurement and the pins of `fixtures`.
fn problems(measured: &Measured, fixtures: &[&str]) -> Vec<String> {
    let pins = pins();
    let mut out = Vec::new();
    for (key, (count, note)) in pins
        .iter()
        .filter(|(k, _)| fixtures.contains(&k.0.as_str()))
    {
        let got = measured.counts.get(key).copied().unwrap_or(0);
        if got > *count && key.2 != "equal" {
            out.push(format!("class grew {count} -> {got}: {key:?}"));
        } else if got < *count && key.2 == "equal" {
            out.push(format!("equal positions fell {count} -> {got}: {key:?}"));
        } else if got != *count {
            out.push(format!(
                "count changed {count} -> {got} (update the pin): {key:?}"
            ));
        }
        if needs_note(key) && note.trim().is_empty() {
            out.push(format!("class without a note naming it: {key:?}"));
        }
    }
    for (key, got) in &measured.counts {
        if key.2 == FALSE_NO_GOALS {
            out.push(format!(
                "\"no goals\" where Lean shows goals at {got} positions (never pinned): {key:?}"
            ));
            continue;
        }
        if !pins.contains_key(key) {
            out.push(format!("new class with {got} positions: {key:?}"));
        }
    }
    out
}

fn dump(measured: &Measured) {
    if std::env::var_os("OXILEAN_GATE_PIN_DUMP").is_none() {
        return;
    }
    let pins = pins();
    let mut table = String::from("# fixture\tdecl\tkind\tcause\tcount\tnote\n");
    for (key, count) in &measured.counts {
        let note = pins.get(key).map(|(_, n)| n.as_str()).unwrap_or("");
        table.push_str(&format!(
            "{}\t{}\t{}\t{}\t{count}\t{note}\n",
            key.0, key.1, key.2, key.3
        ));
    }
    let dir = std::env::temp_dir();
    let _ = std::fs::write(dir.join("plain_goal_pins.measured.tsv"), table);
    let _ = std::fs::write(
        dir.join("plain_goal_positions.tsv"),
        measured.positions.join("\n") + "\n",
    );
    eprintln!("plainGoal measurement written below {}", dir.display());
}

#[test]
fn plain_goal_at_every_position_equals_the_oracle_or_a_pinned_class() {
    if crate::test_data::absent() {
        return;
    }
    let names = all_fixtures();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    assert!(refs.len() >= 63, "fixtures found: {}", refs.len());
    let measured = match measure(&refs, plain_options(), None) {
        Ok(m) => m,
        Err(e) => panic!("{e}"),
    };
    dump(&measured);
    let bad = problems(&measured, &refs);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn planted_fault_plain_goal_first_goal_only_is_caught() {
    if crate::test_data::absent() {
        return;
    }
    let mut options = plain_options();
    options.faults.plain_goal_first_only = true;
    let measured = match measure(FAULT_FIXTURES, options, None) {
        Ok(m) => m,
        Err(e) => panic!("{e}"),
    };
    let bad = problems(&measured, FAULT_FIXTURES);
    assert!(
        bad.iter()
            .any(|b| b.contains("grew") || b.contains("new class")),
        "the gate passed with one goal per answer: {bad:?}"
    );
}

/// The fixtures where a run of a tactic that ran several times failed beside a run that closed
/// its goal (`all_goals assumption`, `<;> exact hp`).
const MULTI_RUN_FIXTURES: &[&str] = &["r3f_repeat_ok", "v03_combinators", "r3j_failed_run"];

/// Where one run of a step failed beside another run that closed its goal, the answer is `null`
/// (the goals there are not known), never "no goals": the planted fault that drops the failed
/// run's side and answers from the others must be caught as a false "no goals".
#[test]
fn planted_fault_unknown_run_dropped_is_caught() {
    if crate::test_data::absent() {
        return;
    }
    let mut options = plain_options();
    options.faults.plain_goal_drops_unknown_run = true;
    let measured = match measure(MULTI_RUN_FIXTURES, options, None) {
        Ok(m) => m,
        Err(e) => panic!("{e}"),
    };
    let bad = problems(&measured, MULTI_RUN_FIXTURES);
    for name in MULTI_RUN_FIXTURES {
        assert!(
            bad.iter()
                .any(|b| b.contains("never pinned") && b.contains(name)),
            "the gate passed {name} with the failed run's side dropped: {bad:?}"
        );
    }
}

/// Positions inside the names of `intro a b` differ again when `intro` runs as one part.
#[test]
fn planted_fault_merged_intro_parts_is_caught() {
    if crate::test_data::absent() {
        return;
    }
    let measured = match measure(
        FAULT_FIXTURES,
        plain_options(),
        Some(oxilean_elab::tactic::trace::TraceFault::MergedIntroParts),
    ) {
        Ok(m) => m,
        Err(e) => panic!("{e}"),
    };
    let bad = problems(&measured, FAULT_FIXTURES);
    assert!(
        bad.iter().any(|b| b.contains("s03_intro_exact_apply"))
            && bad.iter().any(|b| b.contains("s09_unicode")),
        "the gate passed with merged intro parts: {bad:?}"
    );
}

// ── the tactic hover against plainGoal (GK-m05) ─────────────────────────────────────────────

/// The fixture whose every position the hover check visits.
const HOVER_FIXTURE: &str = "v02_nested_focus";

/// Positions where the hover shows a tactic's goals, and where they differ from plainGoal's.
fn hover_mismatches(options: ServerOptions) -> Result<(usize, Vec<String>), String> {
    let src = fixture(HOVER_FIXTURE);
    let uri = fixture_uri(HOVER_FIXTURE);
    let mut editor = Editor::start(options);
    editor.open(&uri, &src);
    let (mut line, mut character) = (0u32, 0u32);
    let mut compared = 0;
    let mut bad = Vec::new();
    for ch in src.chars() {
        let params = json!({"textDocument": {"uri": uri},
                            "position": {"line": line, "character": character}});
        let plain = editor
            .call("oxilean/plainGoal", params.clone())
            .ok_or("plainGoal not answered")?;
        let hover = editor
            .call("textDocument/hover", params)
            .ok_or("hover not answered")?;
        let text = hover["contents"]["value"].as_str().unwrap_or_default();
        let at = format!("{}:{character}", line + 1);
        if let Some(rest) = text.split_once("**Goals here**").map(|(_, r)| r) {
            compared += 1;
            let goals = rest
                .split_once(":\n\n")
                .map(|(_, g)| g.trim_end_matches('\n'))
                .unwrap_or_default();
            match plain["rendered"].as_str() {
                Some(r) if r == goals => {}
                other => bad.push(format!("{at}: hover {goals:?}, plainGoal {other:?}")),
            }
        } else if !plain.is_null() && text.contains("**Tactic**") {
            bad.push(format!("{at}: a tactic hover without the goals"));
        } else if plain.is_null() && text.contains("**Tactic**") {
            bad.push(format!(
                "{at}: a tactic hover where plainGoal selects no step"
            ));
        }
        if ch == '\n' {
            line += 1;
            character = 0;
        } else {
            character += ch.len_utf16() as u32;
        }
    }
    editor.finish()?;
    Ok((compared, bad))
}

#[test]
fn hover_goals_equal_plain_goal_at_every_position() {
    if crate::test_data::absent() {
        return;
    }
    let (compared, bad) = match hover_mismatches(plain_options()) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    assert!(compared > 100, "tactic hovers compared: {compared}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn planted_fault_hover_goals_after_is_caught() {
    if crate::test_data::absent() {
        return;
    }
    let mut options = plain_options();
    options.faults.hover_goals_after = true;
    let (_, bad) = match hover_mismatches(options) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    assert!(
        !bad.is_empty(),
        "the hover check passed with the after-state rule"
    );
}
