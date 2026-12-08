//! The content of one box of a graph mode: a title with a mark, then rows (hypotheses, goals,
//! errors, notes), each wrapped to the box width. The same rows give the drawn lines and the
//! navigation regions, so the two cannot drift apart.

use crate::text;
use crate::theme::Role;
use oxilean_infoview::protocol::{
    ChangeKind, GoalChange, Hypothesis, Node, NodeKind, ProofDag, Severity, StepErrorKind,
};

/// A piece of text with its role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seg {
    /// The text (no line breaks).
    pub text: String,
    /// How it is coloured.
    pub role: Role,
}

impl Seg {
    /// A segment.
    pub fn new(text: impl Into<String>, role: Role) -> Self {
        Self {
            text: text.into(),
            role,
        }
    }
}

/// One drawn line: segments left to right.
pub type Line = Vec<Seg>;

/// The display width of a line.
pub fn line_width(line: &Line) -> usize {
    line.iter().map(|s| text::width(&s.text)).sum()
}

/// The plain text of a line.
pub fn line_text(line: &Line) -> String {
    line.iter().map(|s| s.text.as_str()).collect()
}

/// What a row of a box stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowKind {
    /// Line `i` of the expression a data-flow box shows in full (its title is cut).
    Expr(usize),
    /// Hypothesis line `i` of the box (in a data-flow box: visible binding `i`).
    Hyp(usize),
    /// Goal `i` of the box.
    Goal(usize),
    /// Error or warning `i` of the box.
    Error(usize),
    /// A note (not selectable).
    Note,
    /// The box itself: its title row and its notes, for a box with notes only (a step that
    /// closed its goal, a step that changed nothing), so a click on its title or on its
    /// completion row, and the keyboard, select it.
    Box,
}

impl RowKind {
    /// Whether the row can be selected.
    pub fn selectable(self) -> bool {
        !matches!(self, RowKind::Note)
    }
}

/// One row of a box: what it stands for, its wrapped lines, and the text `y` copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentRow {
    /// What the row stands for.
    pub kind: RowKind,
    /// The lines (at least one).
    pub lines: Vec<Line>,
    /// The text copied by `y`.
    pub copy: String,
}

/// The mark in front of a box title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// No mark.
    None,
    /// The step failed and the error is reported.
    Error,
    /// The step failed inside `first` / `try` / `repeat` / `any_goals` (not reported).
    Caught,
    /// The named outcome `unsupported tactic: X`.
    Unsupported,
    /// A data-flow node the elaborator did not elaborate (a named outcome).
    NotElaborated,
    /// A data-flow node with an error that was not elaborated either.
    ErrorNotElaborated,
}

impl Mark {
    /// The glyph shown before the title.
    pub fn glyph(self) -> &'static str {
        match self {
            Mark::None => "",
            Mark::Error => "✗ ",
            Mark::Caught => "~ ",
            Mark::Unsupported | Mark::NotElaborated => "⊘ ",
            Mark::ErrorNotElaborated => "✗⊘ ",
        }
    }

    /// The glyphs of the mark with the role of each, as the legend shows them (data-flow boxes
    /// draw their marks so; the tableau draws the whole mark in the box's state colour).
    pub fn parts(self) -> Vec<(&'static str, Role)> {
        match self {
            Mark::None => Vec::new(),
            Mark::Error => vec![("✗ ", Role::Error)],
            Mark::Caught => vec![("~ ", Role::Dim)],
            Mark::Unsupported | Mark::NotElaborated => vec![("⊘ ", Role::Unsupported)],
            Mark::ErrorNotElaborated => vec![("✗", Role::Error), ("⊘ ", Role::Unsupported)],
        }
    }
}

/// How a box is framed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoxState {
    /// A reported error.
    Error,
    /// An unsupported tactic.
    Unsupported,
    /// The step under the cursor.
    Current,
    /// Done: the step and its subproof are complete.
    Complete,
    /// A leaf that leaves goals open.
    Open,
    /// Anything else.
    Inactive,
    /// A data-flow box: framed in the colour of its node kind.
    Kind(Role),
}

impl BoxState {
    /// The border role.
    pub fn role(self) -> Role {
        match self {
            BoxState::Error => Role::Error,
            BoxState::Unsupported => Role::Unsupported,
            BoxState::Current => Role::CurrentBorder,
            BoxState::Complete => Role::Complete,
            BoxState::Open => Role::Incomplete,
            BoxState::Inactive => Role::Border,
            BoxState::Kind(role) => role,
        }
    }
}

/// How much a box shows (zoom).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Zoom {
    /// Hypotheses, goals and errors.
    #[default]
    Full,
    /// Goals and errors; hypotheses as a count.
    Goals,
    /// Titles only.
    Titles,
}

impl Zoom {
    /// One level closer (more detail).
    pub fn zoom_in(self) -> Self {
        match self {
            Zoom::Titles => Zoom::Goals,
            Zoom::Goals | Zoom::Full => Zoom::Full,
        }
    }
    /// One level farther (less detail).
    pub fn zoom_out(self) -> Self {
        match self {
            Zoom::Full => Zoom::Goals,
            Zoom::Goals | Zoom::Titles => Zoom::Titles,
        }
    }
    /// The name shown in the status line.
    pub fn name(self) -> &'static str {
        match self {
            Zoom::Full => "full",
            Zoom::Goals => "goals",
            Zoom::Titles => "titles",
        }
    }
}

/// Everything one box shows, before it is placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxContent {
    /// The node (index into the DAG's nodes or the flow graph's nodes).
    pub node: usize,
    /// The title text (one line, before truncation).
    pub title: String,
    /// The title mark.
    pub mark: Mark,
    /// The frame.
    pub state: BoxState,
    /// The rows.
    pub rows: Vec<ContentRow>,
    /// The time shown on the bottom border (`m`), when on and measured.
    pub time: Option<String>,
    /// The icon before the title (data flow: the node kind) and its role.
    pub icon: Option<(String, Role)>,
    /// A short text after the title (data flow: `2→` for several outgoing edges).
    pub badge: Option<String>,
    /// How many buses enter the box (each gets a column of its own on the border; the title
    /// leaves room for them).
    pub ports_in: usize,
}

impl BoxContent {
    /// The number of content lines (all rows).
    pub fn line_count(&self) -> usize {
        self.rows.iter().map(|r| r.lines.len()).sum()
    }

    /// The widest content line.
    pub fn content_width(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|r| r.lines.iter())
            .map(line_width)
            .max()
            .unwrap_or(0)
    }
}

/// What a box is built with.
#[derive(Clone, Copy, Debug)]
pub struct BoxOptions {
    /// The widest text inside a box (cells; the box adds 2 for its border and 2 for padding).
    pub max_text: usize,
    /// The zoom level.
    pub zoom: Zoom,
    /// Whether times are shown.
    pub timing: bool,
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
        // protocol crate): no colour (never a guessed one).
        _ => Role::Plain,
    }
}

/// The role of hypothesis name `name` in a goal whose diff entry is `entry`.
fn hyp_name_role(entry: Option<&GoalChange>, name: &str) -> Role {
    match entry {
        Some(e) if e.change == ChangeKind::Added => Role::Added,
        Some(e) => e
            .hyps
            .iter()
            .find(|h| h.name == name)
            .map_or(Role::HypName, |h| change_role(h.change)),
        None => Role::HypName,
    }
}

/// The wrapped lines of one hypothesis line `names : type (:= value)`.
pub fn hypothesis_lines(
    hyp: &Hypothesis,
    entry: Option<&GoalChange>,
    max: usize,
) -> (Vec<Line>, String) {
    let names = hyp.names.join(" ");
    let mut body = format!("{names} : {}", hyp.ty);
    if let Some(v) = &hyp.value {
        body.push_str(" := ");
        body.push_str(v);
    }
    let roles: Vec<Role> = hyp.names.iter().map(|n| hyp_name_role(entry, n)).collect();
    let type_role = if roles.iter().all(|r| *r == Role::Added) {
        Role::Added
    } else if roles.contains(&Role::Changed) {
        Role::Changed
    } else {
        Role::Goal
    };
    let wrapped = text::wrap(&body, max, 4);
    let names_len = names.len();
    let mut lines = Vec::new();
    // The first line starts with the names: colour each name; the rest is the type.
    for (i, w) in wrapped.iter().enumerate() {
        if i == 0 && w.len() >= names_len {
            let mut line: Line = Vec::new();
            for (k, (n, r)) in hyp.names.iter().zip(roles.iter()).enumerate() {
                if k > 0 {
                    line.push(Seg::new(" ", Role::Plain));
                }
                line.push(Seg::new(n.clone(), *r));
            }
            let rest = &w[names_len..];
            if let Some(after) = rest.strip_prefix(" : ") {
                line.push(Seg::new(" : ", Role::Separator));
                line.push(Seg::new(after, type_role));
            } else {
                line.push(Seg::new(rest, type_role));
            }
            lines.push(line);
        } else {
            lines.push(vec![Seg::new(w.clone(), type_role)]);
        }
    }
    (lines, body)
}

/// The wrapped lines of a goal `tag ⊢ target`.
pub fn goal_lines(
    user_name: Option<&str>,
    target: &str,
    target_role: Role,
    max: usize,
) -> (Vec<Line>, String) {
    let tag = user_name.map(|t| format!("{t} ")).unwrap_or_default();
    let body = format!("{tag}⊢ {target}");
    let wrapped = text::wrap(&body, max, 2);
    let mut lines = Vec::new();
    for (i, w) in wrapped.iter().enumerate() {
        if i == 0 {
            let mut line: Line = Vec::new();
            let mut rest = w.as_str();
            if !tag.is_empty() && rest.starts_with(&tag) {
                line.push(Seg::new(tag.trim_end(), Role::Tag));
                line.push(Seg::new(" ", Role::Plain));
                rest = &rest[tag.len()..];
            }
            if let Some(after) = rest.strip_prefix("⊢ ") {
                line.push(Seg::new("⊢ ", Role::Separator));
                line.push(Seg::new(after, target_role));
            } else {
                line.push(Seg::new(rest, target_role));
            }
            lines.push(line);
        } else {
            lines.push(vec![Seg::new(w.clone(), target_role)]);
        }
    }
    (lines, target.to_string())
}

pub(crate) fn note(textual: &str, role: Role, max: usize) -> ContentRow {
    ContentRow {
        kind: RowKind::Note,
        lines: text::wrap(textual, max, 2)
            .into_iter()
            .map(|l| vec![Seg::new(l, role)])
            .collect(),
        copy: textual.to_string(),
    }
}

pub(crate) fn message_row(
    index: usize,
    glyph: &str,
    message: &str,
    role: Role,
    max: usize,
) -> ContentRow {
    let shown = text::with_glyph(glyph, message);
    ContentRow {
        kind: RowKind::Error(index),
        lines: text::wrap(&shown, max, 2)
            .into_iter()
            .map(|l| vec![Seg::new(l, role)])
            .collect(),
        copy: message.to_string(),
    }
}

/// Whether a node failed visibly: a reported error, or the named outcome `unsupported tactic`.
/// (A failure caught by `first`, `try`, `repeat` or `any_goals` is part of a step that
/// succeeded, as in Lean, and does not count.)
pub fn failed_visibly(node: &Node) -> bool {
    node.unsupported.is_some()
        || node
            .error
            .as_ref()
            .is_some_and(|e| e.reported || matches!(e.kind, StepErrorKind::Unsupported { .. }))
}

/// Whether node `id` of `dag` is done, the one rule behind every completion mark (the `✓` of a
/// box, its complete frame, the `✓` of a row of the compact tree): the node is complete
/// (`is_complete`), has no error, and no step of its syntactic subtree (the node and the steps
/// nested in it) failed visibly ([`failed_visibly`]).
pub fn is_done(dag: &ProofDag, id: usize) -> bool {
    let Some(node) = dag.nodes.get(id) else {
        return false;
    };
    if !node.is_complete || node.error.is_some() {
        return false;
    }
    let mut stack: Vec<usize> = vec![id];
    let mut seen = vec![false; dag.nodes.len()];
    while let Some(k) = stack.pop() {
        let Some(n) = dag.nodes.get(k) else {
            continue;
        };
        if std::mem::replace(&mut seen[k], true) {
            continue;
        }
        if failed_visibly(n) {
            return false;
        }
        stack.extend(n.step_children.iter().copied());
    }
    true
}

/// The notes of a step that left no new or changed goal: one per reason its goals are gone
/// (closed with the completion mark only when `done`), else `(no goals)` or `no change`.
fn gone_notes(node: &Node, done: Done, max: usize) -> Vec<ContentRow> {
    let count = |kind: ChangeKind| node.diff.goals.iter().filter(|e| e.change == kind).count();
    let mut rows = Vec::new();
    if count(ChangeKind::Closed) > 0 {
        rows.push(match done {
            Done::Yes => note("✓ goal closed", Role::Complete, max),
            Done::ThisRun => note(
                "goal closed by this run; another run is not complete",
                Role::Dim,
                max,
            ),
            Done::No => note(
                "goal closed; a step inside it is not complete",
                Role::Dim,
                max,
            ),
        });
    }
    if count(ChangeKind::Admitted) > 0 {
        rows.push(note("goal admitted after an error", Role::Warning, max));
    }
    if count(ChangeKind::Sorry) > 0 {
        rows.push(note("goal admitted by sorry", Role::Warning, max));
    }
    let aside = count(ChangeKind::SetAside);
    if aside > 0 {
        rows.push(note(
            &format!("{} set aside, still open", text::count(aside, "goal")),
            Role::Dim,
            max,
        ));
    }
    if count(ChangeKind::Removed) > 0 {
        rows.push(note("goal gone", Role::Dim, max));
    }
    if rows.is_empty() {
        rows.push(if node.goals_before.is_empty() {
            note("(no goals)", Role::Dim, max)
        } else {
            note("no change", Role::Dim, max)
        });
    }
    rows
}

/// The title of a proof node: its text on one line (`by` for a block).
pub fn node_title(node: &Node) -> String {
    match node.kind {
        NodeKind::Block => "by".to_string(),
        _ => text::collapse_whitespace(text::first_line(&node.text)),
    }
}

/// Whether a node of a box is done (see [`is_done`]), and its whole unit with it: the
/// completion mark is drawn only when every run of the box is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Done {
    /// The node and every other run of its box are done.
    Yes,
    /// The node is done, another run of its box is not.
    ThisRun,
    /// The node is not done.
    No,
}

/// Running row indices of a box (rows of several runs share one box: their indices go on).
#[derive(Clone, Copy, Debug, Default)]
struct RowCounters {
    hyps: usize,
    goals: usize,
    errors: usize,
}

/// The rows of one node of a box (see [`proof_box`]), numbered from `counters`.
fn node_rows(
    node: &Node,
    done: Done,
    opts: BoxOptions,
    counters: &mut RowCounters,
) -> Vec<ContentRow> {
    let max = opts.max_text;
    let mut rows = Vec::new();
    let (goals, entries): (Vec<_>, Vec<Option<&GoalChange>>) = if node.kind == NodeKind::Block {
        (
            node.goals_before.iter().collect(),
            vec![None; node.goals_before.len()],
        )
    } else {
        node.diff
            .goals
            .iter()
            .filter(|e| matches!(e.change, ChangeKind::Added | ChangeKind::Changed))
            .filter_map(|e| {
                e.after_index
                    .and_then(|i| node.goals_after.get(i))
                    .map(|g| (g, Some(e)))
            })
            .unzip()
    };
    if opts.zoom != Zoom::Titles {
        if let Some(first) = goals.first() {
            if opts.zoom == Zoom::Full {
                for h in &first.hyps {
                    let (lines, _) = hypothesis_lines(h, entries[0], max);
                    rows.push(ContentRow {
                        kind: RowKind::Hyp(counters.hyps),
                        lines,
                        copy: copy_hyp(h),
                    });
                    counters.hyps += 1;
                }
            } else if !first.hyps.is_empty() {
                let n: usize = first.hyps.iter().map(|h| h.names.len()).sum();
                rows.push(note(&format!("({n} hypotheses)"), Role::Dim, max));
            }
        }
        for (g, e) in goals.iter().zip(entries.iter()) {
            let role = match e {
                Some(e) if e.change == ChangeKind::Added => Role::Added,
                Some(e) if e.target.is_some() => Role::Changed,
                _ => Role::Goal,
            };
            let (lines, copy) = goal_lines(g.user_name.as_deref(), &g.target, role, max);
            rows.push(ContentRow {
                kind: RowKind::Goal(counters.goals),
                lines,
                copy,
            });
            counters.goals += 1;
        }
        if node.after_not_run && node.kind != NodeKind::Block && node.error.is_none() {
            // The goals after it are not known (S2-04 of round 3).
            rows.push(note(crate::state::not_run_text(node), Role::Dim, max));
        } else if goals.is_empty() && node.kind != NodeKind::Block && node.error.is_none() {
            rows.extend(gone_notes(node, done, max));
        }
    }
    if let Some(err) = &node.error {
        let (glyph, role) = match (&err.kind, err.reported) {
            (StepErrorKind::Unsupported { .. }, _) => ("⊘ ", Role::Unsupported),
            (_, true) => ("✗ ", Role::Error),
            (_, false) => ("~ ", Role::Dim),
        };
        let message = match &err.kind {
            StepErrorKind::Unsupported { tactic } if err.message.is_empty() => {
                format!("unsupported tactic: {tactic}")
            }
            _ => err.message.clone(),
        };
        if opts.zoom != Zoom::Titles {
            rows.push(message_row(counters.errors, glyph, &message, role, max));
            counters.errors += 1;
        }
    }
    if opts.zoom != Zoom::Titles {
        for d in node
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
        {
            rows.push(message_row(
                counters.errors,
                "⚠ ",
                &d.message,
                Role::Warning,
                max,
            ));
            counters.errors += 1;
        }
    }
    rows
}

/// The plain text of rows (to compare the runs of a unit).
fn rows_text(rows: &[ContentRow]) -> Vec<String> {
    rows.iter()
        .flat_map(|r| r.lines.iter().map(line_text))
        .collect()
}

/// The mark of one node.
fn node_mark(node: &Node) -> Mark {
    match &node.error {
        Some(e) if matches!(e.kind, StepErrorKind::Unsupported { .. }) => Mark::Unsupported,
        Some(e) if e.reported => Mark::Error,
        Some(_) => Mark::Caught,
        None if node.unsupported.is_some() => Mark::Unsupported,
        None => Mark::None,
    }
}

/// The content of the box of a unit (see [`super::units`]) in the semantic tableau: the nodes
/// `members` of `dag` (the runs of one written tactic, block, part or header; the first is the
/// box's node).
///
/// What a box shows (stated in the legend): a `by` block's box shows the goal its block starts
/// from; any other box shows the goals the step produced (the goals after it that are new or
/// changed), with the hypotheses of the first of them coloured by the step's diff; a step that
/// produced none says why its goals are gone: `✓ goal closed` only when it closed a goal and is
/// done ([`is_done`]), `goal admitted after an error`, `goal admitted by sorry`,
/// `N goals set aside, still open`, else `no change`; then its error (reported or caught) and
/// the warnings of its diagnostics. A unit of several runs (badge `×N`) shows the rows once,
/// under `each of the N runs:`, when every run gives the same rows, else each run's rows under
/// `run k of N:`. `also` names the other units it works on goals of.
pub fn proof_box(
    dag: &ProofDag,
    members: &[usize],
    state: BoxState,
    also: &[String],
    opts: BoxOptions,
) -> BoxContent {
    let max = opts.max_text;
    let nodes: Vec<&Node> = members.iter().filter_map(|m| dag.nodes.get(*m)).collect();
    let Some(first) = nodes.first() else {
        return BoxContent {
            node: members.first().copied().unwrap_or(0),
            title: String::new(),
            mark: Mark::None,
            state,
            rows: Vec::new(),
            time: None,
            icon: None,
            badge: None,
            ports_in: 1,
        };
    };
    let mut counters = RowCounters::default();
    let mut rows = Vec::new();
    let unit_done = nodes.iter().all(|n| is_done(dag, n.id));
    let done_of = |n: &Node| match (is_done(dag, n.id), unit_done) {
        (true, true) => Done::Yes,
        (true, false) => Done::ThisRun,
        (false, _) => Done::No,
    };
    if nodes.len() == 1 {
        rows = node_rows(first, done_of(first), opts, &mut counters);
    } else {
        let alone: Vec<Vec<String>> = nodes
            .iter()
            .map(|n| rows_text(&node_rows(n, done_of(n), opts, &mut RowCounters::default())))
            .collect();
        let same = alone.windows(2).all(|w| w[0] == w[1]);
        if same {
            if opts.zoom != Zoom::Titles {
                rows.push(note(
                    &format!("each of the {} runs:", nodes.len()),
                    Role::Dim,
                    max,
                ));
            }
            rows.extend(node_rows(first, done_of(first), opts, &mut counters));
        } else {
            for (k, n) in nodes.iter().enumerate() {
                if opts.zoom != Zoom::Titles {
                    rows.push(note(
                        &format!("run {} of {}:", k + 1, nodes.len()),
                        Role::Dim,
                        max,
                    ));
                }
                rows.extend(node_rows(n, done_of(n), opts, &mut counters));
            }
        }
    }
    if opts.zoom != Zoom::Titles {
        for t in also {
            rows.push(note(
                &format!("↖ also works on a goal of {t}"),
                Role::Dim,
                max,
            ));
        }
    }
    let marks: Vec<Mark> = nodes.iter().map(|n| node_mark(n)).collect();
    let mark = [Mark::Unsupported, Mark::Error, Mark::Caught]
        .into_iter()
        .find(|m| marks.contains(m))
        .unwrap_or(Mark::None);
    let time = opts.timing.then(|| {
        let times: Option<Vec<u64>> = nodes.iter().map(|n| n.elapsed_us).collect();
        times.map_or("—".to_string(), |t| text::format_micros(t.iter().sum()))
    });
    BoxContent {
        node: first.id,
        title: node_title(first),
        mark,
        state,
        rows,
        time,
        icon: None,
        badge: (nodes.len() > 1).then(|| format!("×{}", nodes.len())),
        ports_in: 1,
    }
}

/// The text `y` copies for a hypothesis line.
pub fn copy_hyp(h: &Hypothesis) -> String {
    let mut s = format!("{} : {}", h.names.join(" "), h.ty);
    if let Some(v) = &h.value {
        s.push_str(" := ");
        s.push_str(v);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hypothesis_lines_colour_names_and_wrap() {
        let h = Hypothesis::new(vec!["p".into(), "q".into()], "Prop");
        let (lines, copy) = hypothesis_lines(&h, None, 40);
        assert_eq!(copy, "p q : Prop");
        assert_eq!(line_text(&lines[0]), "p q : Prop");
        assert_eq!(lines[0][0].role, Role::HypName);
        let long = Hypothesis::new(vec!["h".into()], "a ∧ b ∧ c ∧ d ∧ e ∧ f ∧ g");
        let (lines, _) = hypothesis_lines(&long, None, 10);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| line_width(l) <= 10));
    }

    #[test]
    fn goal_lines_keep_tag_and_turnstile() {
        let (lines, copy) = goal_lines(Some("left"), "p", Role::Goal, 30);
        assert_eq!(line_text(&lines[0]), "left ⊢ p");
        assert_eq!(lines[0][0].role, Role::Tag);
        assert_eq!(copy, "p");
    }

    #[test]
    fn zoom_levels_step() {
        assert_eq!(Zoom::Full.zoom_out(), Zoom::Goals);
        assert_eq!(Zoom::Goals.zoom_out(), Zoom::Titles);
        assert_eq!(Zoom::Titles.zoom_out(), Zoom::Titles);
        assert_eq!(Zoom::Titles.zoom_in(), Zoom::Goals);
        assert_eq!(Zoom::Full.zoom_in(), Zoom::Full);
    }
}
