//! The goal requests and the tactic hover, all from the infoview snapshot of the elaboration
//! (never from the text of the file):
//!
//! - `oxilean/plainGoal`: the shape of Lean's `$/lean/plainGoal` (`Lean/Server/FileWorker/
//!   RequestHandling.lean`, `handlePlainGoal`): `null` when the cursor selects no tactic step,
//!   or when one of the sides it shows is the goals after a step that did not run or that a
//!   failure stopped (unknown goals, never "no goals", even beside another run of the step);
//!   `{ "rendered": "no goals", "goals": [] }` when it selects steps whose shown goals are
//!   empty; otherwise `goals` holds every shown goal printed as Lean prints it, and `rendered`
//!   each one in a `lean` code block, joined with `"\n---\n"`. The steps and the side (goals
//!   before or after) are chosen by Lean's rule (`goalsAt?`), implemented in
//!   `oxilean_infoview::dag::cursor`.
//! - `oxilean/tacticState`: the selected steps with their goals before and after and the goal
//!   diff (computed once, in the protocol crate), or the named reason why the declaration has
//!   no trace.
//! - hover over a tactic: the step the cursor selects and the goals shown there, taken from
//!   [`shown_goals`], the function `oxilean/plainGoal` answers from (one rule for both: Lean's
//!   `goalsAt?`).

use super::bridge::to_json;
use crate::lsp::JsonValue;
use oxilean_infoview::protocol::{Block, Node, ProofState, Side, Snapshot};

/// The goals the infoview shows at the snapshot's cursor, printed as Lean prints them, with the
/// selected steps (`None`: the cursor selects no tactic step, or the goals there are not known).
/// `oxilean/plainGoal` and the tactic hover both answer from this function.
///
/// The goals after a step that did not run, or that a failure stopped, are not known (S2-04 of
/// round 3). When the cursor selects several runs of one step (`all_goals exact hp`, `<;>`) and
/// one of them stopped, the goals of the other runs alone would be a part of the state presented
/// as the whole (the empty list of a run that closed its goal read as "no goals"): nothing is
/// shown then either, as the cursor of the protocol crate decides ([`unknown_goals_step`]).
pub fn shown_goals(snapshot: &Snapshot) -> Option<(Vec<&Node>, Vec<Side>, Vec<String>)> {
    let block = snapshot.block.as_ref()?;
    let ProofState::Traced { dag, current } = &block.proof else {
        return None;
    };
    current.node?;
    if unknown_goals_step(snapshot).is_some() {
        return None;
    }
    let mut nodes = Vec::new();
    let mut sides = Vec::new();
    for shown in &current.shown {
        if let Some(node) = dag.nodes.get(shown.node) {
            nodes.push(node);
            sides.push(shown.side);
        }
    }
    if nodes.is_empty() {
        return None;
    }
    let goals = current.goals.iter().map(|g| g.pretty.clone()).collect();
    Some((nodes, sides, goals))
}

/// The first selected step whose goals after are shown and not known
/// ([`Node::after_not_run`]): where the cursor shows such a side, no goal is shown at all.
pub fn unknown_goals_step(snapshot: &Snapshot) -> Option<&Node> {
    let block = snapshot.block.as_ref()?;
    let ProofState::Traced { dag, current } = &block.proof else {
        return None;
    };
    current
        .shown
        .iter()
        .filter(|s| s.side == Side::After)
        .filter_map(|s| dag.nodes.get(s.node))
        .find(|n| n.after_not_run)
}

/// The `oxilean/plainGoal` result for a snapshot.
pub fn plain_goal(snapshot: &Snapshot) -> JsonValue {
    let Some((_, _, goals)) = shown_goals(snapshot) else {
        return JsonValue::Null;
    };
    let rendered = render_goals(&goals);
    JsonValue::Object(vec![
        ("rendered".to_string(), JsonValue::String(rendered)),
        (
            "goals".to_string(),
            JsonValue::Array(goals.into_iter().map(JsonValue::String).collect()),
        ),
    ])
}

/// Lean's rendering of printed goals: `no goals`, or each goal in a `lean` code block, joined
/// with a horizontal rule.
pub fn render_goals(goals: &[String]) -> String {
    if goals.is_empty() {
        return "no goals".to_string();
    }
    goals
        .iter()
        .map(|g| format!("```lean\n{g}\n```"))
        .collect::<Vec<_>>()
        .join("\n---\n")
}

fn block_header(block: &Block) -> JsonValue {
    JsonValue::Object(vec![
        ("index".to_string(), JsonValue::Number(block.decl as f64)),
        (
            "name".to_string(),
            block
                .name
                .clone()
                .map(JsonValue::String)
                .unwrap_or(JsonValue::Null),
        ),
        (
            "keyword".to_string(),
            JsonValue::String(block.keyword.clone()),
        ),
        ("status".to_string(), to_json(&block.status)),
        ("range".to_string(), to_json(&block.range)),
    ])
}

/// The `oxilean/tacticState` result for a snapshot:
///
/// ```text
/// { uri, generation, position,
///   decl: null | { index, name, keyword, status, range },
///   proof: "none" | "traced" | "untraced",
///   reason: <UntracedReason, for "untraced">,
///   current: <Current, for "traced">,
///   steps: [ { node, side, name, text, range, kind, goals_before, goals_after, diff,
///              is_complete, error, unsupported, diagnostics } ],
///   diagnostics_here }
/// ```
pub fn tactic_state(snapshot: &Snapshot) -> JsonValue {
    let mut entries = vec![
        (
            "uri".to_string(),
            snapshot
                .uri
                .clone()
                .map(JsonValue::String)
                .unwrap_or(JsonValue::Null),
        ),
        (
            "generation".to_string(),
            JsonValue::Number(snapshot.generation as f64),
        ),
        ("position".to_string(), to_json(&snapshot.position)),
    ];
    match snapshot.block.as_ref() {
        None => {
            entries.push(("decl".to_string(), JsonValue::Null));
            entries.push(("proof".to_string(), JsonValue::String("none".to_string())));
        }
        Some(block) => {
            entries.push(("decl".to_string(), block_header(block)));
            match &block.proof {
                ProofState::Untraced { reason } => {
                    entries.push((
                        "proof".to_string(),
                        JsonValue::String("untraced".to_string()),
                    ));
                    entries.push(("reason".to_string(), to_json(reason)));
                }
                ProofState::Traced { dag, current } => {
                    entries.push(("proof".to_string(), JsonValue::String("traced".to_string())));
                    entries.push(("current".to_string(), to_json(current)));
                    let steps = current
                        .shown
                        .iter()
                        .filter_map(|shown| {
                            let node = dag.nodes.get(shown.node)?;
                            let side = match shown.side {
                                Side::Before => "before",
                                Side::After => "after",
                                // Never produced by this server (a value of a newer peer).
                                _ => return None,
                            };
                            Some(JsonValue::Object(vec![
                                ("node".to_string(), JsonValue::Number(node.id as f64)),
                                ("side".to_string(), JsonValue::String(side.to_string())),
                                ("name".to_string(), JsonValue::String(node.name.clone())),
                                ("text".to_string(), JsonValue::String(node.text.clone())),
                                ("kind".to_string(), to_json(&node.kind)),
                                ("range".to_string(), to_json(&node.range)),
                                ("goals_before".to_string(), to_json(&node.goals_before)),
                                ("goals_after".to_string(), to_json(&node.goals_after)),
                                ("diff".to_string(), to_json(&node.diff)),
                                ("is_complete".to_string(), JsonValue::Bool(node.is_complete)),
                                ("error".to_string(), to_json(&node.error)),
                                ("unsupported".to_string(), to_json(&node.unsupported)),
                                ("diagnostics".to_string(), to_json(&node.diagnostics)),
                            ]))
                        })
                        .collect();
                    entries.push(("steps".to_string(), JsonValue::Array(steps)));
                }
                // Never produced by this server (Unknown: a value of a newer peer; or a variant
                // of a newer protocol crate).
                _ => {
                    entries.push((
                        "proof".to_string(),
                        JsonValue::String("unknown".to_string()),
                    ));
                }
            }
        }
    }
    entries.push((
        "diagnostics_here".to_string(),
        to_json(&snapshot.diagnostics_here),
    ));
    JsonValue::Object(entries)
}

/// The tactic hover at the snapshot's cursor: the byte range of the selected step and the
/// markdown naming it with the goals [`shown_goals`] gives (exactly what `oxilean/plainGoal`
/// answers there). `None` where the cursor selects no step. `after_state_fault` is the planted
/// fault `hover_goals_after` of the gate: the goals after the first selected step, the rule the
/// hover had before it shared plainGoal's.
pub fn tactic_hover(
    snapshot: &Snapshot,
    after_state_fault: bool,
) -> Option<((usize, usize), String)> {
    let Some((nodes, sides, goals)) = shown_goals(snapshot) else {
        // A selected step whose goals after are not known: the hover names the step and says
        // why no goal is shown, never "no goals".
        let node = unknown_goals_step(snapshot)?;
        let range = (node.range.start.byte?, node.range.end.byte?);
        let first_line = node.text.trim().lines().next().unwrap_or_default();
        let md = format!(
            "**Tactic** `{}`\n\n**Goals here**: {}\n",
            first_line.replace('`', "'"),
            node.not_run_text(),
        );
        return Some((range, md));
    };
    let first = nodes.first()?;
    let goals = if after_state_fault {
        first.goals_after.iter().map(|g| g.pretty.clone()).collect()
    } else {
        goals
    };
    let range = (first.range.start.byte?, first.range.end.byte?);
    let first_line = first.text.trim().lines().next().unwrap_or_default();
    let side = |s: &Side| match s {
        Side::Before => "before",
        Side::After => "after",
        _ => "unknown side",
    };
    let shown: Vec<&str> = sides.iter().map(side).collect();
    let what = if nodes.len() == 1 {
        format!("the goals {} it", shown.join(""))
    } else {
        format!("the goals of {} runs ({})", nodes.len(), shown.join(", "))
    };
    let md = format!(
        "**Tactic** `{}`\n\n**Goals here** ({what}):\n\n{}\n",
        first_line.replace('`', "'"),
        render_goals(&goals),
    );
    Some((range, md))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendering_follows_lean() {
        assert_eq!(render_goals(&[]), "no goals");
        assert_eq!(
            render_goals(&["⊢ p".to_string(), "h : q\n⊢ r".to_string()]),
            "```lean\n⊢ p\n```\n---\n```lean\nh : q\n⊢ r\n```"
        );
    }
}
