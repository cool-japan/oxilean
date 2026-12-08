//! The overlays: help (from the key tables), legend (what colours and marks mean in the
//! mode), the declaration selector, and a full message.

use super::frame::{status_mark, status_name};
use super::{put_line, put_text, wrap_line};
use crate::keys::{mode_table, Binding, GLOBAL, OUTLINE, SERVERS};
use crate::model::{ClickAction, ClickTarget, DisplayMode, Model, Overlay};
use crate::scene::content::{Line, Seg};
use crate::text;
use crate::theme::{Role, Theme};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line as TLine;
use ratatui::widgets::{Block, BorderType, Clear, Widget};

fn binding_lines(title: &str, table: &[Binding]) -> Vec<Line> {
    let mut out: Vec<Line> = vec![vec![Seg::new(title.to_string(), Role::Title)]];
    for b in table {
        out.push(vec![
            Seg::new(format!("  {}", text::pad(b.label, 9)), Role::Accent),
            Seg::new(b.help, Role::Plain),
        ]);
    }
    out
}

/// The lines of the help overlay: the global bindings and the mode's.
pub fn help_lines(mode: DisplayMode) -> Vec<Line> {
    let mut lines = binding_lines("Everywhere", GLOBAL);
    let table = mode_table(mode);
    lines.push(Vec::new());
    if table.is_empty() {
        lines.push(vec![Seg::new(
            format!(
                "{} (no keys of its own: it names the slot's state, no graph)",
                mode.name()
            ),
            Role::Title,
        )]);
    } else {
        lines.extend(binding_lines(mode.name(), table));
    }
    lines.push(Vec::new());
    lines.extend(binding_lines("Declaration selector (f)", OUTLINE));
    lines.push(Vec::new());
    lines.extend(binding_lines("Server selector (s, attached)", SERVERS));
    lines.push(Vec::new());
    lines.push(vec![Seg::new(
        "Mouse: click selects a row / a step / a declaration; the wheel scrolls (Shift: sideways).",
        Role::Dim,
    )]);
    lines
}

fn legend_row(glyph: &str, role: Role, what: &str) -> Line {
    vec![
        Seg::new(format!("  {} ", text::pad(glyph, 3)), role),
        Seg::new(what.to_string(), Role::Plain),
    ]
}

/// The legend of mode 4: the kinds present in the graph (with the colours and icons the boxes
/// use), the marks and the edges.
fn data_flow_legend(model: &Model) -> Vec<Line> {
    use crate::scene::flow::{kind_description, kind_icon, kind_role, kinds_present};
    let mut l: Vec<Line> = vec![vec![Seg::new("Boxes", Role::Title)]];
    l.push(vec![Seg::new(
        "  One box per node of the term's data flow: its source text on the top border, the bindings visible there (+ marks the ones it introduces), then its expected type (⊢) or type (:).",
        Role::Plain,
    )]);
    match model.flow_dag() {
        Some((dag, _)) => {
            l.push(Vec::new());
            l.push(vec![Seg::new("Node kinds in this graph", Role::Title)]);
            for k in kinds_present(dag) {
                l.push(legend_row(kind_icon(k), kind_role(k), kind_description(k)));
            }
        }
        None => l.push(vec![Seg::new(
            "  (no graph here: no node kinds to list)",
            Role::Dim,
        )]),
    }
    // The frame of the node under the cursor: thick and bold, in its kind's colour.
    let current_role = model
        .flow_dag()
        .and_then(|(dag, c)| c.node.and_then(|n| dag.node(n)))
        .map_or(Role::Plain, |n| kind_role(n.kind));
    l.push(legend_row(
        "┏┓",
        current_role,
        "the node under the cursor: a thick frame in its kind's colour",
    ));
    l.push(Vec::new());
    l.push(vec![Seg::new("Edges", Role::Title)]);
    l.push(vec![Seg::new(
        "  One line per pair of boxes. Its label names the part (body, cond, arg 1, …) and, in this colour, the name used:",
        Role::Plain,
    )]);
    l.push(legend_row(
        "x",
        Role::UseLabel,
        "a use of the binding x (x×2: used twice)",
    ));
    l.push(legend_row(
        "2→",
        Role::Accent,
        "lines leave the box to 2 other boxes",
    ));
    l.push(Vec::new());
    l.push(vec![Seg::new("Marks", Role::Title)]);
    l.push(legend_row("✗", Role::Error, "an error inside the node"));
    l.push(legend_row(
        "⊘",
        Role::Unsupported,
        "not elaborated by OxiLean (a named outcome; the row says why)",
    ));
    l.push(legend_row("⚠", Role::Warning, "warning"));
    l.push(legend_row(
        "✓",
        Role::Complete,
        "complete: the node and its parts have no error and no sorry",
    ));
    l.push(legend_row(
        "+",
        Role::Added,
        "a binding the node introduces",
    ));
    l
}

/// The lines of the legend overlay for the model's mode.
pub fn legend_lines(model: &Model) -> Vec<Line> {
    let mode = model.mode;
    let mut l: Vec<Line> = Vec::new();
    match mode {
        DisplayMode::Tableau => {
            l.push(vec![Seg::new("Boxes", Role::Title)]);
            l.push(vec![Seg::new(
                "  A `by` block's box shows the goal the block starts from. Every other box is a node of Lean's info tree (a tactic, the `by` token, a `·`, a header, a part of a tactic, a separator) and shows the goals it produced (new or changed goals after it), with the hypotheses of the first one; or ✓ when it closed its goal.",
                Role::Plain,
            )]);
            l.push(vec![Seg::new(
                "  An edge joins the step that created a goal to the step that works on it.",
                Role::Plain,
            )]);
            l.push(legend_row(
                "┏┓",
                Role::CurrentBorder,
                "the step under the cursor (thick border)",
            ));
            l.push(legend_row(
                "╭╮",
                Role::Error,
                "a failed step (its error is reported)",
            ));
            l.push(legend_row(
                "╭╮",
                Role::Unsupported,
                "unsupported tactic: a named outcome, no goals invented",
            ));
            l.push(legend_row(
                "╭╮",
                Role::Complete,
                "done: the step and its subproof are complete",
            ));
            l.push(legend_row(
                "╭╮",
                Role::Incomplete,
                "a leaf that leaves goals open",
            ));
            l.push(legend_row("╭╮", Role::Border, "any other step"));
        }
        DisplayMode::Compact => {
            l.push(vec![Seg::new("Columns", Role::Title)]);
            l.push(vec![Seg::new(
                "  Current: the goals Lean's infoview shows at the cursor. Before / After: the goals before and after the step under the cursor.",
                Role::Plain,
            )]);
        }
        DisplayMode::Tree => {
            l.push(vec![Seg::new("Steps", Role::Title)]);
            l.push(vec![Seg::new(
                "  The tactic steps as written (nesting under ·, case, first, have := by). ▶ marks the step under the cursor; a click moves the cursor to a step.",
                Role::Plain,
            )]);
        }
        DisplayMode::DataFlow => return data_flow_legend(model),
        DisplayMode::EffectFlow => {
            l.push(vec![Seg::new(mode.name(), Role::Title)]);
            l.push(vec![Seg::new(
                "  The effect slot's state in plain words: what is under the cursor and why there is no graph. No colours or marks of its own: this release draws no effect-flow graph.",
                Role::Plain,
            )]);
            return l;
        }
    }
    l.push(Vec::new());
    l.push(vec![Seg::new("Marks", Role::Title)]);
    l.push(legend_row("✗", Role::Error, "error (reported)"));
    l.push(legend_row(
        "~",
        Role::Dim,
        "failed inside first / try / repeat / any_goals (not reported)",
    ));
    l.push(legend_row("⊘", Role::Unsupported, "unsupported tactic: X"));
    l.push(legend_row("⚠", Role::Warning, "warning"));
    l.push(legend_row(
        "✓",
        Role::Complete,
        "goal closed, the step done (no error in it)",
    ));
    l.push(legend_row(
        "",
        Role::Warning,
        "goal admitted after an error / by sorry: not proved",
    ));
    l.push(Vec::new());
    l.push(vec![Seg::new(
        "Changes made by the step (from the server's diff)",
        Role::Title,
    )]);
    l.push(legend_row("abc", Role::Added, "added"));
    l.push(legend_row("abc", Role::Changed, "changed"));
    l.push(legend_row("abc", Role::Removed, "removed / closed"));
    l.push(Vec::new());
    l.push(vec![Seg::new("Text", Role::Title)]);
    l.push(legend_row("h", Role::HypName, "hypothesis name"));
    l.push(legend_row("⊢ p", Role::Goal, "goal / type"));
    l.push(legend_row("tag", Role::Tag, "case tag"));
    l
}

fn popup(theme: &Theme, buf: &mut Buffer, area: Rect, title: &str, hint: &str) -> Rect {
    Clear.render(area, buf);
    buf.set_style(area, theme.base());
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(Role::Accent))
        .title_top(TLine::from(format!(" {title} ")).style(theme.style(Role::Accent)))
        .title_bottom(
            TLine::from(format!(" {hint} "))
                .style(theme.style(Role::Dim))
                .right_aligned(),
        );
    let inner = block.inner(area);
    block.render(area, buf);
    inner
}

fn draw_lines(theme: &Theme, buf: &mut Buffer, inner: Rect, lines: &[Line]) {
    let max = usize::from(inner.width.saturating_sub(2)).max(1);
    let wrapped: Vec<Line> = lines.iter().flat_map(|l| wrap_line(l, max, 4)).collect();
    for (i, l) in wrapped.iter().enumerate() {
        let y = inner.y + u16::try_from(i).unwrap_or(u16::MAX);
        if y >= inner.y + inner.height {
            break;
        }
        put_line(
            buf,
            theme,
            inner.x + 1,
            y,
            l,
            inner.width.saturating_sub(2),
            Style::default(),
        );
    }
}

/// Where the help splits into two columns: the empty line nearest the middle.
fn help_split(lines: &[Line]) -> usize {
    let mid = lines.len() / 2;
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.is_empty())
        .min_by_key(|(i, _)| i.abs_diff(mid))
        .map_or(mid, |(i, _)| i)
}

fn wrapped_height(lines: &[Line], width: u16) -> u16 {
    let max = usize::from(width.saturating_sub(4)).max(1);
    let n: usize = lines.iter().map(|l| wrap_line(l, max, 4).len()).sum();
    u16::try_from(n + 2).unwrap_or(u16::MAX)
}

/// Draws the open overlay inside `frame`.
pub fn draw_overlay(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    frame: Rect,
    targets: &mut Vec<ClickTarget>,
) {
    let Some(overlay) = &model.overlay else {
        return;
    };
    match overlay {
        Overlay::Help => {
            let lines = help_lines(model.mode);
            let room = frame.height.saturating_sub(2);
            let w = frame.width.saturating_sub(4).min(84);
            if wrapped_height(&lines, w) <= room {
                // Bottom right.
                let h = wrapped_height(&lines, w);
                let r = Rect::new(
                    frame.right().saturating_sub(w + 1),
                    frame.bottom().saturating_sub(h + 1),
                    w,
                    h,
                );
                let inner = popup(theme, buf, r, "Help", "? / Esc close");
                draw_lines(theme, buf, inner, &lines);
            } else {
                // Too tall for one column: two columns, split at the section break nearest
                // the middle (every line stays visible on a terminal of the usual size).
                let w2 = frame.width.saturating_sub(4).min(168);
                let half = w2 / 2;
                let split = help_split(&lines);
                let (left, right) = lines.split_at(split);
                let h = wrapped_height(left, half)
                    .max(wrapped_height(right, half))
                    .min(room);
                let r = super::centered(frame, w2, h);
                let inner = popup(theme, buf, r, "Help", "? / Esc close");
                let lw = inner.width / 2;
                draw_lines(
                    theme,
                    buf,
                    Rect::new(inner.x, inner.y, lw, inner.height),
                    left,
                );
                draw_lines(
                    theme,
                    buf,
                    Rect::new(inner.x + lw, inner.y, inner.width - lw, inner.height),
                    right.strip_prefix(&[Vec::new()][..]).unwrap_or(right),
                );
            }
        }
        Overlay::Legend => {
            let lines = legend_lines(model);
            let w = frame.width.saturating_sub(4).min(76);
            let h = wrapped_height(&lines, w).min(frame.height.saturating_sub(2));
            // Bottom left.
            let r = Rect::new(frame.x + 1, frame.bottom().saturating_sub(h + 1), w, h);
            let inner = popup(
                theme,
                buf,
                r,
                &format!("Legend · {}", model.mode.name()),
                "L / Esc close",
            );
            draw_lines(theme, buf, inner, &lines);
        }
        Overlay::Message { title, text: body } => {
            let lines: Vec<Line> = body
                .lines()
                .map(|l| vec![Seg::new(l.to_string(), Role::Plain)])
                .collect();
            let w = frame.width.saturating_sub(8).min(100);
            let h = wrapped_height(&lines, w)
                .min(frame.height.saturating_sub(2))
                .max(3);
            let r = super::centered(frame, w, h);
            let inner = popup(theme, buf, r, title, "y copy · Esc close");
            draw_lines(theme, buf, inner, &lines);
        }
        Overlay::Outline { highlighted } => {
            draw_outline(model, theme, buf, frame, *highlighted, targets);
        }
        Overlay::Servers {
            rows,
            highlighted,
            why,
        } => draw_servers(model, theme, buf, frame, (rows, *highlighted, why), targets),
    }
}

/// The server selector: one row per live language server (workspace folder, focused file,
/// editor, process id, age); the followed one is marked.
fn draw_servers(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    frame: Rect,
    (rows, highlighted, why): (&[crate::servers::ServerRow], usize, &str),
    targets: &mut Vec<ClickTarget>,
) {
    let w = frame.width.saturating_sub(6).min(120);
    let n = u16::try_from(rows.len()).unwrap_or(u16::MAX);
    let h = (n + 4).max(5).min(frame.height.saturating_sub(2));
    let r = super::centered(frame, w, h);
    let inner = popup(
        theme,
        buf,
        r,
        "Language servers",
        "j/k move · Enter follow · Esc close",
    );
    if inner.height == 0 {
        return;
    }
    put_text(
        buf,
        theme,
        inner.x + 1,
        inner.y,
        &text::truncate(why, usize::from(inner.width.saturating_sub(2))),
        Role::Dim,
        inner.width.saturating_sub(1),
    );
    let header: Line = vec![Seg::new(
        format!(
            "  {} {} {} {} {}",
            text::pad("WORKSPACE", 40),
            text::pad("FILE", 24),
            text::pad("EDITOR", 14),
            text::pad("PID", 8),
            "AGE"
        ),
        Role::Title,
    )];
    if inner.height > 1 {
        put_line(
            buf,
            theme,
            inner.x,
            inner.y + 1,
            &header,
            inner.width,
            Style::default(),
        );
    }
    if rows.is_empty() {
        if inner.height > 2 {
            put_text(
                buf,
                theme,
                inner.x + 2,
                inner.y + 2,
                "(no live server)",
                Role::Dim,
                inner.width.saturating_sub(2),
            );
        }
        return;
    }
    let followed = model.followed.as_ref().map(|f| f.instance);
    let room = usize::from(inner.height.saturating_sub(2));
    let start = if rows.len() <= room {
        0
    } else {
        highlighted.saturating_sub(room / 2).min(rows.len() - room)
    };
    for (i, row) in rows.iter().enumerate().skip(start).take(room) {
        let y = inner.y + 2 + u16::try_from(i - start).unwrap_or(0);
        let file = row
            .file_uri
            .as_deref()
            .map_or_else(|| "-".to_string(), text::file_name_of_uri);
        let line: Line = vec![
            Seg::new(
                if followed == Some(row.instance) {
                    "▸ "
                } else {
                    "  "
                },
                Role::Accent,
            ),
            Seg::new(
                text::pad(&text::truncate_left(&row.workspace_label(), 39), 40),
                Role::Title,
            ),
            Seg::new(
                format!(
                    " {} {} {} {}",
                    text::pad(&text::truncate(&file, 23), 24),
                    text::pad(
                        &text::truncate(row.editor.as_deref().unwrap_or("-"), 13),
                        14
                    ),
                    text::pad(&row.pid().to_string(), 8),
                    crate::servers::age_text(row.age_secs)
                ),
                Role::Plain,
            ),
        ];
        let extra = if i == highlighted {
            theme.selection().add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        if i == highlighted {
            buf.set_style(Rect::new(inner.x, y, inner.width, 1), extra);
        }
        put_line(buf, theme, inner.x, y, &line, inner.width, extra);
        targets.push(ClickTarget {
            area: Rect::new(inner.x, y, inner.width, 1),
            action: ClickAction::PickServer(row.instance),
        });
    }
}

fn draw_outline(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    frame: Rect,
    highlighted: usize,
    targets: &mut Vec<ClickTarget>,
) {
    let Some(snap) = &model.snapshot else {
        return;
    };
    let w = frame.width.saturating_sub(10).min(96);
    let n = u16::try_from(snap.outline.len()).unwrap_or(u16::MAX);
    let h = (n + 2).max(3).min(frame.height.saturating_sub(4));
    let r = super::centered(frame, w, h);
    let file = snap
        .uri
        .as_deref()
        .map(text::file_name_of_uri)
        .unwrap_or_default();
    let inner = popup(
        theme,
        buf,
        r,
        &format!("Declarations · {file}"),
        "j/k move · Enter jump · Esc close",
    );
    let rows = usize::from(inner.height);
    let start = if snap.outline.len() <= rows {
        0
    } else {
        highlighted
            .saturating_sub(rows / 2)
            .min(snap.outline.len() - rows)
    };
    let shown_decl = snap.block.as_ref().map(|b| b.decl);
    for (i, e) in snap.outline.iter().enumerate().skip(start).take(rows) {
        let y = inner.y + u16::try_from(i - start).unwrap_or(0);
        let (mark, role) = status_mark(&e.status);
        // A declaration without a name (an `example`) leaves the column empty: the keyword and
        // the line beside it are what Lean shows of it.
        let name = e.name.clone().unwrap_or_default();
        let mut line: Line = vec![
            Seg::new(
                if shown_decl == Some(e.index) {
                    "▸ "
                } else {
                    "  "
                },
                Role::Accent,
            ),
            Seg::new(format!("{mark} "), role),
            Seg::new(format!("{:<9} ", e.keyword), Role::Accent),
            Seg::new(text::pad(&text::truncate(&name, 28), 29), Role::Title),
            Seg::new(format!("L{:<5}", e.range.start.line + 1), Role::Dim),
        ];
        let mut facts = vec![status_name(&e.status)];
        if e.steps > 0 {
            facts.push(format!("{} steps", e.steps));
        } else if e.tactic_blocks > 0 {
            facts.push("by, not traced".to_string());
        }
        if e.errors > 0 {
            facts.push(text::count(e.errors, "error"));
        }
        if e.warnings > 0 {
            facts.push(text::count(e.warnings, "warning"));
        }
        line.push(Seg::new(facts.join(" · "), Role::Dim));
        let extra = if i == highlighted {
            theme.selection().add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        if i == highlighted {
            buf.set_style(Rect::new(inner.x, y, inner.width, 1), extra);
        }
        put_line(buf, theme, inner.x, y, &line, inner.width, extra);
        targets.push(ClickTarget {
            area: Rect::new(inner.x, y, inner.width, 1),
            action: ClickAction::PickOutline(i),
        });
    }
}
