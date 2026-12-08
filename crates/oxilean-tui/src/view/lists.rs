//! Mode 1 (compact: Before / Current / After columns) and mode 3 (compact tree: a steps sidebar
//! beside the current state).
//!
//! The Current column (mode 1) and the state pane (mode 3) show exactly the goals Lean's
//! infoview shows at the cursor (`current.goals`). Before and After are the goals before and
//! after the step under the cursor, coloured by the step's diff (computed by the server).

use super::frame::status_name;
use super::panels::draw_without_trace;
use super::{put_line, put_text, wrap_line};
use crate::model::{ClickAction, ClickTarget, DisplayMode, Model};
use crate::scene::content::{is_done, node_title, Line, Seg};
use crate::scene::units::Units;
use crate::state::{current_rows, selectable, ItemKind, StateRow};
use crate::text;
use crate::theme::{Role, Theme};
use oxilean_infoview::protocol::{Node, ProofDag, ShownNode, Side, StepErrorKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line as TLine;
use ratatui::widgets::{Block, BorderType, Widget};

/// Draws `rows` in `area` (wrapped), the row `selected` (an index into `rows`) highlighted;
/// selectable rows become click targets selecting their index among the selectable rows.
fn draw_rows(
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    rows: &[(usize, &StateRow)],
    selected: Option<usize>,
    order: &[usize],
    targets: &mut Vec<ClickTarget>,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let max = usize::from(area.width.saturating_sub(1)).max(1);
    let wrapped: Vec<(usize, Vec<Line>)> = rows
        .iter()
        .map(|(i, r)| (*i, wrap_line(&r.line, max, 4)))
        .collect();
    let total: usize = wrapped.iter().map(|(_, l)| l.len()).sum();
    // A list longer than the area keeps its last line for `+N more` (the rows not shown below).
    let full = usize::from(area.height);
    let cut = total > full;
    let h = if cut { full.saturating_sub(1) } else { full };
    // Scroll so that the selected row is visible.
    let mut start_line = 0usize;
    if let Some(sel) = selected {
        let mut line = 0usize;
        for (i, lines) in &wrapped {
            if *i == sel {
                if line + lines.len() > h {
                    start_line = line + lines.len() - h;
                }
                break;
            }
            line += lines.len();
        }
    }
    let mut line_no = 0usize;
    let mut hidden = 0usize;
    for ((i, lines), (_, row)) in wrapped.iter().zip(rows.iter()) {
        let row_start = line_no;
        line_no += lines.len();
        if line_no <= start_line {
            continue;
        }
        let top = row_start.max(start_line) - start_line;
        if line_no > start_line + h {
            // Not shown in full: counted (blank separators are not rows of their own).
            if !row.line.is_empty() {
                hidden += 1;
            }
        }
        if top >= h {
            continue;
        }
        let is_sel = selected == Some(*i);
        let extra = if is_sel {
            theme.selection().add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        let mut drawn = 0u16;
        for (k, l) in lines.iter().enumerate() {
            let abs = row_start + k;
            if abs < start_line {
                continue;
            }
            if abs - start_line >= h {
                break;
            }
            let y = area.y + u16::try_from(abs - start_line).unwrap_or(u16::MAX);
            if is_sel {
                buf.set_style(Rect::new(area.x, y, area.width, 1), extra);
            }
            put_line(
                buf,
                theme,
                area.x + 1,
                y,
                l,
                area.width.saturating_sub(1),
                extra,
            );
            drawn += 1;
        }
        if let Some(pos) = order.iter().position(|o| o == i) {
            if drawn > 0 {
                let y = area.y + u16::try_from(top).unwrap_or(0);
                targets.push(ClickTarget {
                    area: Rect::new(area.x, y, area.width, drawn),
                    action: ClickAction::SelectItem(pos),
                });
            }
        }
    }
    if cut && hidden > 0 {
        let y = area.y + u16::try_from(h).unwrap_or(u16::MAX);
        put_text(
            buf,
            theme,
            area.x + 1,
            y,
            &more_text(hidden),
            Role::Dim,
            area.width.saturating_sub(1),
        );
    }
}

/// The mark at the end of a list cut to its area: how many rows are not shown.
pub fn more_text(hidden: usize) -> String {
    format!("+{hidden} more")
}

fn column(theme: &Theme, buf: &mut Buffer, area: Rect, title: &str, focused: bool) -> Rect {
    let role = if focused { Role::Accent } else { Role::Border };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(role))
        .title_top(
            TLine::from(format!(" {title} ")).style(theme.style(if focused {
                Role::Accent
            } else {
                Role::Title
            })),
        );
    let inner = block.inner(area);
    block.render(area, buf);
    inner
}

fn note(theme: &Theme, buf: &mut Buffer, area: Rect, s: &str, role: Role) {
    for (i, l) in text::wrap(s, usize::from(area.width.saturating_sub(1)).max(1), 0)
        .iter()
        .enumerate()
    {
        let y = area.y + u16::try_from(i).unwrap_or(u16::MAX);
        if y >= area.y + area.height {
            break;
        }
        put_text(
            buf,
            theme,
            area.x + 1,
            y,
            l,
            role,
            area.width.saturating_sub(1),
        );
    }
}

fn plain_rows(rows: &[StateRow]) -> Vec<(usize, &StateRow)> {
    rows.iter().enumerate().collect()
}

/// Splits `area` horizontally by percentages.
/// The weight of the Before and After columns of mode 1.
const SIDE_WEIGHT: u16 = 1;
/// The weight of the Current column of mode 1: twice a side column's.
const CURRENT_WEIGHT: u16 = 2 * SIDE_WEIGHT;

/// Splits `area` into columns whose widths are proportional to `weights` (the last takes the
/// rest of the width).
fn split(area: Rect, weights: &[u16]) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut x = area.x;
    let total: u16 = weights.iter().sum();
    for (i, p) in weights.iter().enumerate() {
        let w = if i + 1 == weights.len() {
            area.x + area.width - x
        } else {
            u16::try_from(u32::from(area.width) * u32::from(*p) / u32::from(total.max(1)))
                .unwrap_or(0)
        };
        out.push(Rect::new(x, area.y, w, area.height));
        x += w;
    }
    out
}

fn errors_height(rows: &[StateRow], area: Rect) -> u16 {
    // Every line of every message (wrapped as `draw_rows` wraps them), up to half the area;
    // a longer list scrolls with the selection.
    let max = usize::from(area.width.saturating_sub(3)).max(1);
    let n: usize = rows
        .iter()
        .filter(|r| r.kind == ItemKind::Error)
        .map(|r| wrap_line(&r.line, max, 4).len())
        .sum();
    if n == 0 {
        0
    } else {
        u16::try_from(n + 2)
            .unwrap_or(u16::MAX)
            .min(area.height / 2)
    }
}

fn shown_side_text(model: &Model) -> String {
    match model.traced() {
        Some((dag, current)) => match current.shown.as_slice() {
            [] => "no step at the cursor".to_string(),
            [one] => {
                let title = dag.nodes.get(one.node).map(node_title).unwrap_or_default();
                let side = match one.side {
                    Side::Before => "before",
                    Side::After => "after",
                    _ => "a side unknown to this client:",
                };
                text::truncate(&format!("{side} {title}"), 40)
            }
            many => format!("{} runs at this place", many.len()),
        },
        None => String::new(),
    }
}

fn draw_errors_section(
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    rows: &[StateRow],
    selected: Option<usize>,
    order: &[usize],
    targets: &mut Vec<ClickTarget>,
) {
    let errs: Vec<(usize, &StateRow)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == ItemKind::Error)
        .collect();
    let inner = column(
        theme,
        buf,
        area,
        &format!("Errors and warnings ({})", errs.len()),
        false,
    );
    draw_rows(theme, buf, inner, &errs, selected, order, targets);
}

/// Draws mode 1.
pub fn draw_compact(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    targets: &mut Vec<ClickTarget>,
) {
    let Some((dag, current)) = model.traced() else {
        draw_without_trace(model, theme, buf, area);
        return;
    };
    let rows = current_rows(model);
    let order = selectable(&rows);
    let selected = order.get(model.compact.selected).copied();
    let eh = errors_height(&rows, area);
    let cols_area = Rect::new(area.x, area.y, area.width, area.height - eh);
    let node = current.node.and_then(|i| dag.nodes.get(i));
    let n_runs = crate::state::shown_nodes(&current.shown).len();
    let runs = if n_runs > 1 {
        format!(" · {n_runs} runs")
    } else {
        String::new()
    };
    let st = &model.compact;
    // Column weights: the Current column holds the state the cursor selects, the Before and
    // After columns its neighbours, so Current gets twice the weight of each of them.
    let weights: Vec<u16> = match (st.show_before, st.show_after) {
        (true, true) => vec![SIDE_WEIGHT, CURRENT_WEIGHT, SIDE_WEIGHT],
        (true, false) => vec![SIDE_WEIGHT, CURRENT_WEIGHT],
        (false, true) => vec![CURRENT_WEIGHT, SIDE_WEIGHT],
        (false, false) => vec![CURRENT_WEIGHT],
    };
    let rects = split(cols_area, &weights);
    let mut it = rects.into_iter();
    if st.show_before {
        if let Some(r) = it.next() {
            let title = node.map_or("Before".to_string(), |n| {
                format!("Before {}{runs}", text::truncate(&node_title(n), 24))
            });
            let inner = column(theme, buf, r, &title, false);
            draw_side(theme, buf, inner, dag, &current.shown, Side::Before);
        }
    }
    if let Some(r) = it.next() {
        let inner = column(
            theme,
            buf,
            r,
            &format!("Current · {}", shown_side_text(model)),
            true,
        );
        let goal_part: Vec<(usize, &StateRow)> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.kind != ItemKind::Error)
            .collect();
        if current.node.is_none() {
            note(theme, buf, inner, "No tactic step at the cursor: Lean's infoview shows no goals here. Move the cursor onto a tactic (n / p).", Role::Dim);
        } else if goal_part.is_empty() {
            note(theme, buf, inner, "✓ no goals", Role::Complete);
        } else {
            draw_rows(theme, buf, inner, &goal_part, selected, &order, targets);
        }
    }
    if st.show_after {
        if let Some(r) = it.next() {
            let inner = column(theme, buf, r, &format!("After{runs}"), false);
            draw_side(theme, buf, inner, dag, &current.shown, Side::After);
        }
    }
    if eh > 0 {
        let er = Rect::new(area.x, area.y + area.height - eh, area.width, eh);
        draw_errors_section(theme, buf, er, &rows, selected, &order, targets);
    }
}

fn draw_side(
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    dag: &ProofDag,
    shown: &[ShownNode],
    side: Side,
) {
    if shown.is_empty() {
        note(theme, buf, area, "(no step at the cursor)", Role::Dim);
        return;
    }
    if side == Side::Unknown {
        note(
            theme,
            buf,
            area,
            "(goals of a side unknown to this client: not shown)",
            Role::Dim,
        );
        return;
    }
    let rows = crate::state::side_rows(dag, shown, side);
    let mut ignore = Vec::new();
    draw_rows(theme, buf, area, &plain_rows(&rows), None, &[], &mut ignore);
}

/// One line of the steps sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepLine {
    /// The node (the representative of its unit, see [`crate::scene::units`]).
    pub node: usize,
    /// The tree prefix (`├─ `, `╰─ `, `│  `): box-drawing glyphs, with the rounded corner `╰`
    /// of the rounded borders every panel and box of this crate is drawn with. (The current
    /// step is marked `▶`, the arrow the canvas uses for its scroll markers.)
    pub prefix: String,
}

/// The drawn units in syntactic order (depth-first over the step nesting of the units: a
/// bullet is the parent of every tactic inside it), one line each, with tree prefixes.
pub fn step_lines(dag: &ProofDag) -> Vec<StepLine> {
    let units = Units::of(dag);
    let n = dag.nodes.len();
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots = Vec::new();
    for &v in &units.reps {
        match units.step_parent(dag, v) {
            Some(p) if p < n => kids[p].push(v),
            _ => roots.push(v),
        }
    }
    let mut out = Vec::new();
    let mut seen = vec![false; n];
    fn walk(
        kids: &[Vec<usize>],
        node: usize,
        prefix: &str,
        last: bool,
        top: bool,
        seen: &mut Vec<bool>,
        out: &mut Vec<StepLine>,
    ) {
        if node >= seen.len() || seen[node] {
            return;
        }
        seen[node] = true;
        let own = if top {
            String::new()
        } else if last {
            format!("{prefix}╰─ ")
        } else {
            format!("{prefix}├─ ")
        };
        out.push(StepLine { node, prefix: own });
        let child_prefix = if top {
            String::new()
        } else if last {
            format!("{prefix}   ")
        } else {
            format!("{prefix}│  ")
        };
        let mine = &kids[node];
        for (i, k) in mine.iter().enumerate() {
            walk(
                kids,
                *k,
                &child_prefix,
                i + 1 == mine.len(),
                false,
                seen,
                out,
            );
        }
    }
    for r in roots {
        walk(&kids, r, "", true, true, &mut seen, &mut out);
    }
    out
}

fn step_line(dag: &ProofDag, units: &Units, l: &StepLine, current: &[usize], timing: bool) -> Line {
    let node = &dag.nodes[l.node];
    let members = units.members_of(l.node);
    let nodes: Vec<&Node> = members.iter().filter_map(|m| dag.nodes.get(*m)).collect();
    let is_current = current.contains(&l.node);
    let marks: Vec<(&'static str, Role)> = nodes
        .iter()
        .filter_map(|n| match &n.error {
            Some(e) if matches!(e.kind, StepErrorKind::Unsupported { .. }) => {
                Some(("⊘ ", Role::Unsupported))
            }
            Some(e) if e.reported => Some(("✗ ", Role::Error)),
            Some(_) => Some(("~ ", Role::Dim)),
            None if n.unsupported.is_some() => Some(("⊘ ", Role::Unsupported)),
            None => None,
        })
        .collect();
    let (mark, role) = ["⊘ ", "✗ ", "~ "]
        .into_iter()
        .find_map(|g| marks.iter().find(|(m, _)| *m == g).copied())
        .unwrap_or(("", Role::Plain));
    let text_role = if is_current {
        Role::Title
    } else if mark.is_empty() {
        Role::Dim
    } else {
        role
    };
    let mut line: Line = vec![
        Seg::new(if is_current { "▶ " } else { "  " }, Role::Accent),
        Seg::new(l.prefix.clone(), Role::Edge),
    ];
    if !mark.is_empty() {
        line.push(Seg::new(mark, role));
    }
    line.push(Seg::new(node_title(node), text_role));
    if nodes.len() > 1 {
        line.push(Seg::new(format!(" ×{}", nodes.len()), Role::Accent));
    }
    if !members.is_empty() && members.iter().all(|m| is_done(dag, *m)) {
        line.push(Seg::new(" ✓", Role::Complete));
    }
    if timing {
        let times: Option<Vec<u64>> = nodes.iter().map(|n| n.elapsed_us).collect();
        line.push(Seg::new(
            format!(
                "  {}",
                times.map_or("—".to_string(), |t| text::format_micros(t.iter().sum()))
            ),
            Role::Dim,
        ));
    }
    line
}

/// The width of mode 3's steps sidebar, from the drawing of [`column`]: its widest line, the
/// blank margin cell every box of this crate keeps before its border
/// ([`crate::scene::layout::BOX_MARGIN`]), and the two border cells; at least its title with
/// the border corners and the spaces around it (the title is drawn as ` title ` on the top
/// border); at most half the area, so the state pane keeps the other half.
fn sidebar_width(widest_line: usize, title_width: usize, area_width: u16) -> usize {
    const BORDER: usize = 2;
    let margin = usize::try_from(crate::scene::layout::BOX_MARGIN).unwrap_or(1);
    let at_least = title_width + 2 + BORDER;
    let at_most = (usize::from(area_width) / 2).max(at_least);
    (widest_line + margin + BORDER).clamp(at_least, at_most)
}

/// Draws mode 3.
pub fn draw_tree(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    targets: &mut Vec<ClickTarget>,
) {
    let Some((dag, current)) = model.traced() else {
        draw_without_trace(model, theme, buf, area);
        return;
    };
    let units = Units::of(dag);
    let shown: Vec<usize> = current
        .shown
        .iter()
        .filter_map(|s| units.rep_of(s.node))
        .collect();
    let lines = step_lines(dag);
    let styled: Vec<Line> = lines
        .iter()
        .map(|l| step_line(dag, &units, l, &shown, model.timing))
        .collect();
    let widest = styled
        .iter()
        .map(crate::scene::content::line_width)
        .max()
        .unwrap_or(0);
    let title = format!("Steps ({})", lines.len());
    let side_w = u16::try_from(sidebar_width(widest, text::width(&title), area.width))
        .unwrap_or(u16::MAX)
        .min(area.width);
    let side = Rect::new(area.x, area.y, side_w, area.height);
    let inner = column(theme, buf, side, &title, false);
    // Centre the current step vertically.
    let cur_line = lines
        .iter()
        .position(|l| shown.contains(&l.node))
        .unwrap_or(0);
    let h = usize::from(inner.height);
    let start = if lines.len() <= h {
        0
    } else {
        cur_line.saturating_sub(h / 2).min(lines.len() - h)
    };
    let skip = usize::from(model.tree.sidebar_scroll);
    for (row, (l, styled)) in lines
        .iter()
        .zip(styled.iter())
        .enumerate()
        .skip(start)
        .take(h)
    {
        let y = inner.y + u16::try_from(row - start).unwrap_or(0);
        let shifted = skip_cells(styled, skip);
        put_line(
            buf,
            theme,
            inner.x,
            y,
            &shifted,
            inner.width,
            Style::default(),
        );
        if let Some(n) = dag.nodes.get(l.node) {
            targets.push(ClickTarget {
                area: Rect::new(inner.x, y, inner.width, 1),
                action: ClickAction::MoveCursor(n.range.start),
            });
        }
    }
    // The state pane.
    let rest = Rect::new(area.x + side_w, area.y, area.width - side_w, area.height);
    let rows = current_rows(model);
    let order = selectable(&rows);
    let selected = order.get(model.tree.selected).copied();
    let eh = errors_height(&rows, rest);
    let state_area = Rect::new(rest.x, rest.y, rest.width, rest.height - eh);
    let inner = column(
        theme,
        buf,
        state_area,
        &format!("State · {}", shown_side_text(model)),
        true,
    );
    let goal_part: Vec<(usize, &StateRow)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind != ItemKind::Error)
        .collect();
    if current.node.is_none() {
        note(
            theme,
            buf,
            inner,
            "No tactic step at the cursor: Lean's infoview shows no goals here.",
            Role::Dim,
        );
    } else if goal_part.is_empty() {
        note(theme, buf, inner, "✓ no goals", Role::Complete);
    } else {
        draw_rows(theme, buf, inner, &goal_part, selected, &order, targets);
    }
    if eh > 0 {
        let er = Rect::new(rest.x, rest.y + rest.height - eh, rest.width, eh);
        draw_errors_section(theme, buf, er, &rows, selected, &order, targets);
    }
    let _ = status_name;
    let _ = DisplayMode::Tree;
}

/// `line` without its first `skip` cells (horizontal scrolling).
fn skip_cells(line: &Line, skip: usize) -> Line {
    if skip == 0 {
        return line.clone();
    }
    let mut left = skip;
    let mut out = Vec::new();
    for seg in line {
        if left == 0 {
            out.push(seg.clone());
            continue;
        }
        let mut kept = String::new();
        for c in seg.text.chars() {
            let w = text::char_width(c);
            if left >= w && left > 0 {
                left -= w;
            } else if left > 0 {
                left = 0;
            } else {
                kept.push(c);
            }
        }
        if !kept.is_empty() {
            out.push(Seg::new(kept, seg.role));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_cells_scrolls_by_display_width() {
        let line = vec![Seg::new("ab", Role::Plain), Seg::new("日本", Role::Goal)];
        assert_eq!(
            crate::scene::content::line_text(&skip_cells(&line, 3)),
            "本"
        );
        assert_eq!(
            crate::scene::content::line_text(&skip_cells(&line, 0)),
            "ab日本"
        );
    }

    #[test]
    fn split_covers_the_area() {
        let parts = split(Rect::new(0, 0, 100, 10), &[1, 2, 1]);
        assert_eq!(parts.iter().map(|r| r.width).sum::<u16>(), 100);
        assert_eq!(parts[0].width, 25);
        assert_eq!(parts[1].width, 50);
    }

    #[test]
    fn sidebar_width_follows_the_column_drawing() {
        // widest line + 1 margin cell + 2 border cells
        assert_eq!(sidebar_width(30, 9, 140), 33);
        // at least ` title ` between the border corners
        assert_eq!(sidebar_width(3, 9, 140), 13);
        // at most half the area
        assert_eq!(sidebar_width(120, 9, 140), 70);
    }
}
