//! The rows of a proof state as the list modes show it (the columns of mode 1, the state pane
//! of mode 3): goal headers, hypotheses, targets, and the errors of the step. The same rows
//! drive the drawing, the `j`/`k` selection, `y` and `e`, so they cannot disagree.

use crate::model::Model;
use crate::scene::content::{copy_hyp, Line, Seg};
use crate::text;
use crate::theme::Role;
use oxilean_infoview::protocol::{
    ChangeKind, Diagnostic, Goal, GoalChange, GoalDiff, Node, ProofDag, ProofState, Severity,
    ShownNode, Side, Stage, StepErrorKind, UntracedReason,
};

/// What a state row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemKind {
    /// `case tag` above a goal (not selectable).
    Header,
    /// A hypothesis line.
    Hyp,
    /// A goal target.
    Goal,
    /// An error or warning.
    Error,
    /// A note or a blank separator (not selectable).
    Note,
}

impl ItemKind {
    /// Whether `j`/`k` can select the row.
    pub fn selectable(self) -> bool {
        matches!(self, ItemKind::Hyp | ItemKind::Goal | ItemKind::Error)
    }
}

/// One row of a state list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateRow {
    /// What it is.
    pub kind: ItemKind,
    /// The line, unwrapped (the view wraps it to the column).
    pub line: Line,
    /// The text `y` copies (and `e` shows for an error).
    pub copy: String,
}

/// How a goal list is coloured.
#[derive(Clone, Copy, Debug)]
pub enum Colouring<'a> {
    /// No colours from a diff.
    Plain,
    /// The goals after a step, coloured by its diff (added, changed).
    After(&'a GoalDiff),
    /// The goals before a step, coloured by its diff (removed, replaced).
    Before(&'a GoalDiff),
}

fn change_role(change: ChangeKind) -> Role {
    match change {
        ChangeKind::Added => Role::Added,
        ChangeKind::Changed => Role::Changed,
        ChangeKind::Removed
        | ChangeKind::Closed
        | ChangeKind::SetAside
        | ChangeKind::Admitted
        | ChangeKind::Sorry => Role::Removed,
        // Unchanged, or a change kind of a newer server (Unknown, or a variant of a newer
        // protocol crate): no diff colour.
        _ => Role::HypName,
    }
}

/// Whether a diff entry stands for a goal before that is gone after the step.
pub fn is_gone(change: ChangeKind) -> bool {
    matches!(
        change,
        ChangeKind::Removed
            | ChangeKind::Closed
            | ChangeKind::SetAside
            | ChangeKind::Admitted
            | ChangeKind::Sorry
    )
}

/// The words for a goal that is gone after a step, by why it is gone (`None`: not gone).
pub fn gone_words(change: ChangeKind) -> Option<&'static str> {
    match change {
        ChangeKind::Closed => Some("closed"),
        ChangeKind::SetAside => Some("set aside, still open"),
        ChangeKind::Admitted => Some("admitted after an error"),
        ChangeKind::Sorry => Some("admitted by sorry"),
        // A diff made without a trace: nothing tells why.
        ChangeKind::Removed => Some("gone"),
        // Added, Changed, Unchanged, Unknown, or a kind of a newer protocol crate.
        _ => None,
    }
}

fn row(kind: ItemKind, line: Line, copy: impl Into<String>) -> StateRow {
    StateRow {
        kind,
        line,
        copy: copy.into(),
    }
}

/// The rows of `goals` (see the module documentation).
pub fn goal_rows(goals: &[Goal], colouring: Colouring<'_>) -> Vec<StateRow> {
    let mut out = Vec::new();
    for (i, g) in goals.iter().enumerate() {
        let (entry, gone, replaced): (Option<&GoalChange>, Option<&str>, bool) = match colouring {
            Colouring::Plain => (None, None, false),
            Colouring::After(d) => (
                d.goals.iter().find(|e| e.after_index == Some(i)),
                None,
                false,
            ),
            Colouring::Before(d) => {
                let gone = d
                    .goals
                    .iter()
                    .find(|e| e.before_index == Some(i) && is_gone(e.change))
                    .and_then(|e| gone_words(e.change));
                let replaced = gone.is_none()
                    && d.goals
                        .iter()
                        .any(|e| e.before_index == Some(i) && e.change == ChangeKind::Changed);
                (None, gone, replaced)
            }
        };
        let removed = gone.is_some();
        if i > 0 {
            out.push(row(ItemKind::Note, Vec::new(), ""));
        }
        if let Some(tag) = &g.user_name {
            let tag_role = match entry.and_then(|e| e.user_name.as_ref()) {
                Some(_) => Role::Changed,
                None if removed => Role::Removed,
                None => Role::Tag,
            };
            let mut line = vec![
                Seg::new("case ", Role::Dim),
                Seg::new(tag.clone(), tag_role),
            ];
            if let Some(words) = gone {
                line.push(Seg::new(format!("  ({words})"), Role::Dim));
            } else if replaced {
                line.push(Seg::new("  (replaced)", Role::Dim));
            }
            out.push(row(ItemKind::Header, line, format!("case {tag}")));
        }
        for h in &g.hyps {
            let mut line: Line = Vec::new();
            for (k, n) in h.names.iter().enumerate() {
                if k > 0 {
                    line.push(Seg::new(" ", Role::Plain));
                }
                let role = if removed {
                    Role::Removed
                } else {
                    match entry {
                        Some(e) if e.change == ChangeKind::Added => Role::Added,
                        Some(e) => e
                            .hyps
                            .iter()
                            .find(|c| &c.name == n)
                            .map_or(Role::HypName, |c| change_role(c.change)),
                        None => Role::HypName,
                    }
                };
                line.push(Seg::new(n.clone(), role));
            }
            line.push(Seg::new(" : ", Role::Separator));
            line.push(Seg::new(
                h.ty.clone(),
                if removed { Role::Removed } else { Role::Goal },
            ));
            if let Some(v) = &h.value {
                line.push(Seg::new(" := ", Role::Separator));
                line.push(Seg::new(v.clone(), Role::Goal));
            }
            out.push(row(ItemKind::Hyp, line, copy_hyp(h)));
        }
        let target_role = if removed {
            Role::Removed
        } else {
            match entry {
                Some(e) if e.change == ChangeKind::Added => Role::Added,
                Some(e) if e.target.is_some() => Role::Changed,
                _ => Role::Goal,
            }
        };
        let mut line = vec![
            Seg::new("⊢ ", Role::Separator),
            Seg::new(g.target.clone(), target_role),
        ];
        if let (Some(words), None) = (gone, &g.user_name) {
            line.push(Seg::new(format!("  ({words})"), Role::Dim));
        } else if replaced && g.user_name.is_none() {
            line.push(Seg::new("  (replaced)", Role::Dim));
        }
        out.push(row(ItemKind::Goal, line, g.target.clone()));
    }
    out
}

/// The distinct nodes of `shown`, in its order (Lean's: the order of the runs).
pub fn shown_nodes(shown: &[ShownNode]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for s in shown {
        if !out.contains(&s.node) {
            out.push(s.node);
        }
    }
    out
}

/// The text shown where the goals after `node` are not known (`Node::after_not_run`, S2-04 of
/// round 3), by why: the step did not run (a named outcome), it failed, or a step inside it
/// stopped (the cursor on a later step of the block selects the block's After side).
pub fn not_run_text(node: &Node) -> &'static str {
    node.not_run_text()
}

/// What a step with no goals on one side says instead: after a step, why its goals are gone
/// (`✓ no goals left` only when the step is done and closed them all, see
/// [`crate::scene::content::is_done`], and every other run shown with it is done too:
/// `others_done`); before a step, `(no goals)`.
fn no_goal_rows(dag: &ProofDag, node: &Node, side: Side, others_done: bool) -> Vec<StateRow> {
    if side == Side::After && node.after_not_run {
        return vec![row(
            ItemKind::Note,
            vec![Seg::new(not_run_text(node), Role::Dim)],
            "",
        )];
    }
    if side != Side::After {
        return vec![row(
            ItemKind::Note,
            vec![Seg::new("(no goals)", Role::Dim)],
            "",
        )];
    }
    let gone: Vec<ChangeKind> = node
        .diff
        .goals
        .iter()
        .filter(|e| e.after_index.is_none() && is_gone(e.change))
        .map(|e| e.change)
        .collect();
    let done = crate::scene::content::is_done(dag, node.id);
    if done && others_done && gone.iter().all(|c| *c == ChangeKind::Closed) {
        return vec![row(
            ItemKind::Note,
            vec![Seg::new("✓ no goals left", Role::Complete)],
            "",
        )];
    }
    let mut parts: Vec<String> = Vec::new();
    for kind in [
        ChangeKind::Closed,
        ChangeKind::Admitted,
        ChangeKind::Sorry,
        ChangeKind::SetAside,
        ChangeKind::Removed,
    ] {
        let n = gone.iter().filter(|c| **c == kind).count();
        if n > 0 {
            parts.push(format!(
                "{} {}",
                text::count(n, "goal"),
                gone_words(kind).unwrap_or("gone")
            ));
        }
    }
    let mut text_ = "no goals left".to_string();
    if !parts.is_empty() {
        text_ = format!("{text_}: {}", parts.join(", "));
    }
    if !done && gone.contains(&ChangeKind::Closed) {
        text_.push_str(" (the step is not complete)");
    } else if !others_done && gone.contains(&ChangeKind::Closed) {
        text_.push_str(" (another run is not complete)");
    }
    vec![row(ItemKind::Note, vec![Seg::new(text_, Role::Dim)], "")]
}

/// The rows of the Before or After column of mode 1 for the nodes the cursor selects
/// (`shown`): each node's goals on `side`, coloured by its diff, in Lean's order. When the
/// cursor selects several runs of a tactic, every run's goals are shown, each under
/// `run k of N` (so the column never shows one run as if it were the step).
pub fn side_rows(dag: &ProofDag, shown: &[ShownNode], side: Side) -> Vec<StateRow> {
    let nodes = shown_nodes(shown);
    let all_done = nodes
        .iter()
        .all(|n| crate::scene::content::is_done(dag, *n));
    let mut out = Vec::new();
    for (k, id) in nodes.iter().enumerate() {
        let Some(node) = dag.nodes.get(*id) else {
            continue;
        };
        if nodes.len() > 1 {
            if k > 0 {
                out.push(row(ItemKind::Note, Vec::new(), ""));
            }
            out.push(row(
                ItemKind::Header,
                vec![Seg::new(
                    format!("run {} of {}:", k + 1, nodes.len()),
                    Role::Accent,
                )],
                "",
            ));
        }
        let (goals, colouring) = match side {
            Side::After => (&node.goals_after, Colouring::After(&node.diff)),
            _ => (&node.goals_before, Colouring::Before(&node.diff)),
        };
        if goals.is_empty() {
            out.extend(no_goal_rows(dag, node, side, all_done));
        } else {
            out.extend(goal_rows(goals, colouring));
        }
    }
    out
}

fn message_row(glyph: &str, message: &str, role: Role) -> StateRow {
    row(
        ItemKind::Error,
        vec![Seg::new(text::with_glyph(glyph, message), role)],
        message,
    )
}

/// The position text `L:C` of a diagnostic in Lean's convention, the one `oxilean check` prints:
/// the line from 1, the column from 0 (counted in the protocol's UTF-16 units, which are the
/// characters of every line without a character outside the Basic Multilingual Plane).
pub fn place(d: &Diagnostic) -> String {
    format!("{}:{}", d.range.start.line + 1, d.range.start.character)
}

/// The name of a diagnostic's stage.
pub fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Parse => "parse",
        Stage::Elaboration => "elaboration",
        Stage::Kernel => "kernel",
        Stage::Tactic => "tactic",
        Stage::Sorry => "sorry",
        Stage::Unverified => "unverified",
        Stage::Unimplemented => "unimplemented",
        _ => "stage unknown to this client",
    }
}

/// The row of a diagnostic.
pub fn diagnostic_row(d: &Diagnostic) -> StateRow {
    let (glyph, role) = match d.severity {
        Severity::Error => ("✗ ", Role::Error),
        Severity::Warning => ("⚠ ", Role::Warning),
        Severity::Information => ("ℹ ", Role::Plain),
        _ => ("? ", Role::Dim),
    };
    let unsupported = d
        .tactic
        .as_ref()
        .is_some_and(|t| matches!(t.error.kind, StepErrorKind::Unsupported { .. }));
    let (glyph, role) = if unsupported {
        ("⊘ ", Role::Unsupported)
    } else {
        (glyph, role)
    };
    // The stage and place follow the first line; the rest of the message comes below.
    let full = text::with_glyph(glyph, &d.message);
    let (first, rest) = match full.split_once('\n') {
        Some((f, r)) => (f.to_string(), Some(r.to_string())),
        None => (full.clone(), None),
    };
    let mut line = vec![
        Seg::new(first, role),
        Seg::new(
            format!("  ({} {})", stage_name(d.stage), place(d)),
            Role::Dim,
        ),
    ];
    if let Some(rest) = rest {
        line.push(Seg::new(format!("\n{rest}"), role));
    }
    row(ItemKind::Error, line, d.message.clone())
}

/// The error rows of a step: its error (reported, caught or unsupported), then the warnings of
/// its diagnostics.
pub fn node_error_rows(node: &Node) -> Vec<StateRow> {
    let mut out = Vec::new();
    if let Some(e) = &node.error {
        let (glyph, role) = match (&e.kind, e.reported) {
            (StepErrorKind::Unsupported { .. }, _) => ("⊘ ", Role::Unsupported),
            (_, true) => ("✗ ", Role::Error),
            (_, false) => ("~ ", Role::Dim),
        };
        let message = match &e.kind {
            StepErrorKind::Unsupported { tactic } if e.message.is_empty() => {
                format!("unsupported tactic: {tactic}")
            }
            _ => e.message.clone(),
        };
        let mut r = message_row(glyph, &message, role);
        if !e.reported {
            r.line.push(Seg::new("  (caught, not reported)", Role::Dim));
        }
        out.push(r);
    }
    for d in node
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
    {
        out.push(diagnostic_row(d));
    }
    out
}

/// The rows of the current state (Current column of mode 1, state pane of mode 3), followed by
/// the errors at the cursor. Without a trace, the declaration's diagnostics.
pub fn current_rows(model: &Model) -> Vec<StateRow> {
    let Some(snap) = &model.snapshot else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut current_node: Option<usize> = None;
    if let Some((dag, current)) = model.traced() {
        let colouring = match current.shown.as_slice() {
            [one] if one.side == Side::After => dag
                .nodes
                .get(one.node)
                .map_or(Colouring::Plain, |n| Colouring::After(&n.diff)),
            _ => Colouring::Plain,
        };
        let not_run = current
            .shown
            .iter()
            .filter(|s| s.side == Side::After)
            .filter_map(|s| dag.nodes.get(s.node))
            .find(|n| n.after_not_run);
        if let Some(n) = not_run {
            // The goals after a selected step are not known: none are shown, as the back end
            // shows none (S2-04 of round 3).
            out.push(row(
                ItemKind::Note,
                vec![Seg::new(not_run_text(n), Role::Dim)],
                "",
            ));
        } else {
            out.extend(goal_rows(&current.goals, colouring));
        }
        current_node = current.node;
        if let Some(node) = current.node.and_then(|i| dag.nodes.get(i)) {
            out.extend(node_error_rows(node));
        }
    }
    let untraced = matches!(
        snap.block.as_ref().map(|b| &b.proof),
        Some(ProofState::Untraced { .. }) | None
    );
    let here: Vec<&Diagnostic> = if untraced {
        match &snap.block {
            Some(b) => b.diagnostics.iter().collect(),
            None => snap.diagnostics_here.iter().collect(),
        }
    } else {
        snap.diagnostics_here
            .iter()
            .filter(|d| d.tactic.as_ref().map(|t| t.node) != current_node || current_node.is_none())
            .collect()
    };
    for d in here {
        out.push(diagnostic_row(d));
    }
    out
}

/// The indices of the selectable rows of `rows`.
pub fn selectable(rows: &[StateRow]) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, r)| r.kind.selectable())
        .map(|(i, _)| i)
        .collect()
}

/// The text explaining why a declaration has no trace.
pub fn untraced_text(reason: &UntracedReason) -> (String, Option<&Diagnostic>) {
    match reason {
        UntracedReason::NoTacticBlocks => (
            "This declaration has no `by` block (a term proof, a definition or a command). Lean's infoview shows no tactic goals here either.".to_string(),
            None,
        ),
        UntracedReason::NotReachedByElaborator { cause } => (
            "The elaborator stopped before it reached the `by` blocks of this declaration; its first error says why.".to_string(),
            cause.as_deref(),
        ),
        UntracedReason::NotProcessed => (
            "This declaration was not processed: an earlier error stopped the elaboration.".to_string(),
            None,
        ),
        UntracedReason::TracingOff => (
            "Tactic tracing is switched off for this elaboration.".to_string(),
            None,
        ),
        // Unknown, or a reason of a newer protocol crate.
        _ => (
            "No trace, for a reason this oxilean-tui does not know (the server is newer).".to_string(),
            None,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_infoview::protocol::Hypothesis;

    /// A diff in which goal `a` (index 0) is gone with `change`.
    fn gone_diff(change: ChangeKind) -> GoalDiff {
        let mut c = GoalChange::new(change);
        c.before = Some("a".into());
        c.before_index = Some(0);
        GoalDiff::new(vec![c])
    }

    fn goal(key: &str, tag: Option<&str>, target: &str) -> Goal {
        let mut g = Goal::new(key, target);
        g.user_name = tag.map(str::to_string);
        g.hyp_names = vec!["p".into()];
        g.hyps = vec![Hypothesis::new(vec!["p".into()], "Prop")];
        g
    }

    #[test]
    fn goal_rows_have_header_hyps_and_target() {
        let rows = goal_rows(
            &[goal("a", Some("left"), "p"), goal("b", None, "q")],
            Colouring::Plain,
        );
        let kinds: Vec<ItemKind> = rows.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            vec![
                ItemKind::Header,
                ItemKind::Hyp,
                ItemKind::Goal,
                ItemKind::Note,
                ItemKind::Hyp,
                ItemKind::Goal
            ]
        );
        assert_eq!(rows[2].copy, "p");
        assert_eq!(rows[1].copy, "p : Prop");
        assert_eq!(selectable(&rows), vec![1, 2, 4, 5]);
    }

    #[test]
    fn removed_goals_are_struck_in_the_before_column() {
        let diff = gone_diff(ChangeKind::Closed);
        let rows = goal_rows(&[goal("a", None, "p")], Colouring::Before(&diff));
        let target = rows
            .iter()
            .find(|r| r.kind == ItemKind::Goal)
            .expect("goal row");
        assert_eq!(target.line[1].role, Role::Removed);
        assert_eq!(target.line[2].text, "  (closed)");
    }

    #[test]
    fn gone_goals_say_why_they_are_gone() {
        for (kind, words) in [
            (ChangeKind::Closed, "  (closed)"),
            (ChangeKind::SetAside, "  (set aside, still open)"),
            (ChangeKind::Admitted, "  (admitted after an error)"),
            (ChangeKind::Sorry, "  (admitted by sorry)"),
        ] {
            let diff = gone_diff(kind);
            let rows = goal_rows(&[goal("a", None, "p")], Colouring::Before(&diff));
            let target = rows
                .iter()
                .find(|r| r.kind == ItemKind::Goal)
                .expect("goal row");
            assert_eq!(target.line[2].text, words, "{kind:?}");
        }
    }
}
