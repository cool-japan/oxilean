//! The view: `view(&Model, &mut Frame) -> Vec<ClickTarget>`. It reads the model (and the
//! scene the update built) and draws; it never lays out a graph and never changes the model.
//! The clickable areas it returns are exactly the ones it drew.
//!
//! - [`frame`]: the frame (title, mode name, cursor, follow), the status bar, the error banner,
//!   the input, output and diagnostics panes;
//! - [`hints`]: the connection hints (searching, no server, awaiting the cursor);
//! - [`canvas`]: the graph modes (the tableau, the data-flow graph) with the camera;
//! - [`flow`]: the data-flow header, mode 4 without a graph, mode 5, the content hint;
//! - [`lists`]: the compact mode and the compact tree;
//! - [`panels`]: what a declaration without a trace (or a command without a parse) shows;
//! - [`overlays`]: help, legend, the declaration selector and the message overlay.

pub mod canvas;
pub mod flow;
pub mod frame;
pub mod hints;
pub mod lists;
pub mod overlays;
pub mod panels;

use crate::areas::areas;
use crate::model::{ClickTarget, DisplayMode, Model};
use crate::scene::content::{Line, Seg};
use crate::text;
use crate::theme::{Role, Theme};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::Frame;

/// Draws `model` on `frame`; returns the clickable areas drawn.
///
/// The layout comes from `model.size` (the update and the view must agree on it). The terminal
/// can already be smaller than that size when the frame is drawn (several resize events in a
/// row: the frame has the newest size, the model the one of the last handled event). In that
/// case the model is drawn on a buffer of its own size and only the part that fits is copied,
/// so no draw ever writes outside the frame's buffer; the event loop then catches up with the
/// next resize message.
pub fn view(model: &Model, frame: &mut Frame<'_>) -> Vec<ClickTarget> {
    let area = frame.area();
    let (w, h) = model.size;
    let laid_out = Rect::new(0, 0, w, h);
    if area == laid_out {
        return draw(model, frame.buffer_mut(), area);
    }
    let mut scratch = Buffer::empty(laid_out);
    let targets = draw(model, &mut scratch, laid_out);
    copy_overlap(&scratch, frame.buffer_mut());
    let visible = area.intersection(laid_out);
    targets
        .into_iter()
        .filter(|t| visible.intersects(t.area))
        .collect()
}

/// Copies the cells of `from` that lie inside `to`'s area.
fn copy_overlap(from: &Buffer, to: &mut Buffer) {
    let overlap = from.area.intersection(to.area);
    for y in overlap.top()..overlap.bottom() {
        for x in overlap.left()..overlap.right() {
            if let (Some(src), Some(dst)) = (from.cell((x, y)), to.cell_mut((x, y))) {
                *dst = src.clone();
            }
        }
    }
}

/// Draws `model` into `buf` (the whole of `area`); returns the clickable areas drawn.
pub fn draw(model: &Model, buf: &mut Buffer, area: Rect) -> Vec<ClickTarget> {
    let theme = Theme::of(model.theme);
    let mut targets = Vec::new();
    buf.set_style(area, theme.base());
    let a = areas(model);
    frame::draw_frame(model, &theme, buf, &a);
    if let Some(banner) = a.banner {
        frame::draw_banner(model, &theme, buf, banner);
    }
    if model.snapshot.is_none() {
        hints::draw_hint(model, &theme, buf, a.main);
    } else {
        if let Some(r) = a.input {
            frame::draw_input(model, &theme, buf, r);
        }
        if let Some(r) = a.output {
            frame::draw_output(model, &theme, buf, r);
        }
        if let (Some(r), Some(t)) = (a.unparsed_notice, crate::areas::unparsed_notice(model)) {
            for (i, l) in text::wrap(&t, usize::from(r.width.saturating_sub(2)).max(1), 2)
                .iter()
                .take(usize::from(r.height))
                .enumerate()
            {
                put_text(
                    buf,
                    &theme,
                    r.x + 1,
                    r.y + u16::try_from(i).unwrap_or(0),
                    l,
                    Role::Error,
                    r.width.saturating_sub(2),
                );
            }
        }
        draw_mode(model, &theme, buf, a.main, &mut targets);
    }
    if let Some(r) = a.diagnostics {
        frame::draw_diagnostics(model, &theme, buf, r, &mut targets);
    }
    frame::draw_status(model, &theme, buf, a.status);
    if model.overlay.is_some() {
        overlays::draw_overlay(model, &theme, buf, a.frame, &mut targets);
    }
    targets
}

fn draw_mode(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    targets: &mut Vec<ClickTarget>,
) {
    match model.mode {
        DisplayMode::Tableau => {
            if model.traced().is_some() {
                canvas::draw_scene(model, theme, buf, area, targets);
            } else {
                panels::draw_without_trace(model, theme, buf, area);
            }
        }
        DisplayMode::Compact => lists::draw_compact(model, theme, buf, area, targets),
        DisplayMode::Tree => lists::draw_tree(model, theme, buf, area, targets),
        DisplayMode::DataFlow => {
            if model.scene.is_some() {
                if let Some(h) = areas(model).graph_header {
                    flow::draw_header(model, theme, buf, h, targets);
                }
                canvas::draw_scene(model, theme, buf, area, targets);
            } else {
                flow::draw_data_flow_panel(model, theme, buf, area);
            }
        }
        DisplayMode::EffectFlow => flow::draw_effect_pane(model, theme, buf, area),
    }
}

/// Wraps a styled line to `max` cells; continuation lines start with `indent` spaces. Breaks at
/// the last space that fits when there is one. A line break inside the text starts a new line
/// (kept as it is, without the continuation indent: multi-line messages carry their own).
pub fn wrap_line(line: &Line, max: usize, indent: usize) -> Vec<Line> {
    let max = max.max(1);
    let indent = indent.min(max.saturating_sub(1));
    let cells: Vec<(char, crate::theme::Role)> = line
        .iter()
        .flat_map(|s| s.text.chars().map(move |c| (c, s.role)))
        .collect();
    let mut out = Vec::new();
    for piece in cells.split(|(c, _)| *c == '\n') {
        out.extend(wrap_cells(piece, max, indent));
    }
    out
}

fn wrap_cells(cells: &[(char, crate::theme::Role)], max: usize, indent: usize) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut start = 0;
    let mut first = true;
    while start < cells.len() || out.is_empty() {
        let room = if first { max } else { max - indent };
        let mut used = 0;
        let mut end = start;
        let mut last_space = None;
        while end < cells.len() {
            let w = text::char_width(cells[end].0);
            if used + w > room {
                break;
            }
            if cells[end].0 == ' ' {
                last_space = Some(end);
            }
            used += w;
            end += 1;
        }
        if end == start && end < cells.len() {
            end += 1;
        }
        let (cut, next) = if end < cells.len() {
            match last_space {
                _ if cells[end].0 == ' ' => (end, end + 1),
                Some(sp) if sp > start => (sp, sp + 1),
                _ => (end, end),
            }
        } else {
            (end, end)
        };
        let mut l: Line = Vec::new();
        if !first && indent > 0 {
            l.push(Seg::new(" ".repeat(indent), crate::theme::Role::Plain));
        }
        for (c, role) in &cells[start..cut] {
            match l.last_mut() {
                Some(seg) if seg.role == *role => seg.text.push(*c),
                _ => l.push(Seg::new(c.to_string(), *role)),
            }
        }
        out.push(l);
        start = next;
        first = false;
        if start >= cells.len() {
            break;
        }
    }
    out
}

/// Writes a styled line at `(x, y)`, at most `max` cells; returns the cells written. The line
/// ends at a line break (wrap with [`wrap_line`] to show the rest).
pub fn put_line(
    buf: &mut Buffer,
    theme: &Theme,
    x: u16,
    y: u16,
    line: &Line,
    max: u16,
    extra: Style,
) -> u16 {
    let mut cx = x;
    let end = x.saturating_add(max);
    for seg in line {
        if cx >= end {
            break;
        }
        let style = theme.style(seg.role).patch(extra);
        let (shown, broken) = match seg.text.split_once('\n') {
            Some((head, _)) => (head, true),
            None => (seg.text.as_str(), false),
        };
        let (nx, _) = buf.set_stringn(cx, y, shown, usize::from(end - cx), style);
        cx = nx;
        if broken {
            break;
        }
    }
    cx - x
}

/// Writes plain text with a role.
pub fn put_text(
    buf: &mut Buffer,
    theme: &Theme,
    x: u16,
    y: u16,
    s: &str,
    role: Role,
    max: u16,
) -> u16 {
    put_line(
        buf,
        theme,
        x,
        y,
        &vec![Seg::new(s, role)],
        max,
        Style::default(),
    )
}

/// A rectangle of `w × h` centred in `area` (clipped to it).
pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::content::line_text;

    #[test]
    fn wrap_line_keeps_roles_and_width() {
        let line = vec![
            Seg::new("h ", Role::HypName),
            Seg::new(": ", Role::Separator),
            Seg::new("p ∧ q ∧ r ∧ s", Role::Goal),
        ];
        let lines = wrap_line(&line, 8, 2);
        assert!(
            lines.iter().all(|l| text::width(&line_text(l)) <= 8),
            "{lines:?}"
        );
        assert_eq!(lines[0][0].role, Role::HypName);
        let joined: Vec<String> = lines
            .iter()
            .map(|l| line_text(l).trim().to_string())
            .collect();
        assert_eq!(joined.join(" "), "h : p ∧ q ∧ r ∧ s");
        assert_eq!(wrap_line(&Vec::new(), 5, 0).len(), 1);
    }
}
