//! Drawing a scene (the tableau, a flow graph) through the camera: edges first, then the boxes
//! with their titles, rows and times, the selection, scroll indicators and the click targets.
//! Everything is clipped cell by cell, wide glyphs included.

use super::put_text;
use crate::model::{ClickAction, ClickTarget, Model};
use crate::scene::content::Line;
use crate::scene::layout::Rect as SRect;
use crate::scene::nav::RowRef;
use crate::scene::{Scene, SceneBox};
use crate::text;
use crate::theme::{Role, Theme};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

/// Scene coordinates seen through the camera into a terminal area.
pub struct Canvas<'a> {
    buf: &'a mut Buffer,
    area: Rect,
    camera: (i32, i32),
}

impl<'a> Canvas<'a> {
    /// A canvas showing scene cell `camera` at the top-left of `area`.
    pub fn new(buf: &'a mut Buffer, area: Rect, camera: (i32, i32)) -> Self {
        Self { buf, area, camera }
    }

    /// The terminal cell of scene cell `(x, y)`, if visible.
    pub fn to_screen(&self, x: i32, y: i32) -> Option<(u16, u16)> {
        let sx = x - self.camera.0;
        let sy = y - self.camera.1;
        if sx < 0 || sy < 0 || sx >= i32::from(self.area.width) || sy >= i32::from(self.area.height)
        {
            return None;
        }
        Some((
            self.area.x + u16::try_from(sx).ok()?,
            self.area.y + u16::try_from(sy).ok()?,
        ))
    }

    /// The visible part of a scene rectangle, in terminal cells.
    pub fn clip(&self, r: SRect) -> Option<Rect> {
        let x0 = (r.x - self.camera.0).max(0);
        let y0 = (r.y - self.camera.1).max(0);
        let x1 = (r.right() - self.camera.0).min(i32::from(self.area.width));
        let y1 = (r.bottom() - self.camera.1).min(i32::from(self.area.height));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(Rect::new(
            self.area.x + u16::try_from(x0).ok()?,
            self.area.y + u16::try_from(y0).ok()?,
            u16::try_from(x1 - x0).ok()?,
            u16::try_from(y1 - y0).ok()?,
        ))
    }

    /// Writes `s` at scene cell `(x, y)`, at most `max` cells wide; cells outside the view are
    /// skipped (a wide glyph only partly visible is skipped).
    pub fn put(&mut self, x: i32, y: i32, s: &str, style: Style, max: usize) -> usize {
        let mut cx = x;
        let mut used = 0;
        for c in s.chars() {
            let w = text::char_width(c);
            if w == 0 {
                continue;
            }
            if used + w > max {
                break;
            }
            let first = self.to_screen(cx, y);
            let last = self.to_screen(cx + i32::try_from(w).unwrap_or(1) - 1, y);
            if let (Some((sx, sy)), Some(_)) = (first, last) {
                let mut tmp = [0u8; 4];
                self.buf
                    .set_stringn(sx, sy, c.encode_utf8(&mut tmp), w, style);
            }
            cx += i32::try_from(w).unwrap_or(1);
            used += w;
        }
        used
    }

    /// Writes a styled line.
    pub fn put_line(
        &mut self,
        theme: &Theme,
        x: i32,
        y: i32,
        line: &Line,
        max: usize,
        extra: Style,
    ) {
        let mut cx = x;
        let mut left = max;
        for seg in line {
            let used = self.put(cx, y, &seg.text, theme.style(seg.role).patch(extra), left);
            cx += i32::try_from(used).unwrap_or(0);
            left = left.saturating_sub(used);
            if left == 0 {
                break;
            }
        }
    }

    /// Sets the style of a visible scene rectangle (patches the existing styles).
    pub fn patch(&mut self, r: SRect, style: Style) {
        if let Some(rr) = self.clip(r) {
            for y in rr.y..rr.y + rr.height {
                for x in rr.x..rr.x + rr.width {
                    if let Some(cell) = self.buf.cell_mut((x, y)) {
                        let s = cell.style().patch(style);
                        cell.set_style(s);
                    }
                }
            }
        }
    }
}

const ROUND: [&str; 6] = ["╭", "╮", "╰", "╯", "─", "│"];
const THICK: [&str; 6] = ["┏", "┓", "┗", "┛", "━", "┃"];

fn draw_box(canvas: &mut Canvas<'_>, theme: &Theme, b: &SceneBox) {
    let r = b.rect;
    let glyphs = if b.current { THICK } else { ROUND };
    let border = theme.style(b.content.state.role());
    let border = if b.current {
        border.add_modifier(Modifier::BOLD)
    } else {
        border
    };
    // Clear the inside.
    for y in r.y..r.bottom() {
        canvas.put(
            r.x,
            y,
            &" ".repeat(usize::try_from(r.w).unwrap_or(0)),
            theme.base(),
            usize::try_from(r.w).unwrap_or(0),
        );
    }
    let inner_w = usize::try_from(r.w - 2).unwrap_or(0);
    let horiz = glyphs[4].repeat(inner_w);
    canvas.put(r.x, r.y, glyphs[0], border, 1);
    canvas.put(r.x + 1, r.y, &horiz, border, inner_w);
    canvas.put(r.right() - 1, r.y, glyphs[1], border, 1);
    canvas.put(r.x, r.bottom() - 1, glyphs[2], border, 1);
    canvas.put(r.x + 1, r.bottom() - 1, &horiz, border, inner_w);
    canvas.put(r.right() - 1, r.bottom() - 1, glyphs[3], border, 1);
    for y in r.y + 1..r.bottom() - 1 {
        canvas.put(r.x, y, glyphs[5], border, 1);
        canvas.put(r.right() - 1, y, glyphs[5], border, 1);
    }
    // Title on the top border: icon, mark, text, badge, cut to the title room as a whole.
    let room = crate::scene::title_room(&b.content, r.w);
    let title_style = if b.current {
        theme.style(Role::Title)
    } else {
        theme.style(Role::Plain)
    };
    let mark_style = theme
        .style(b.content.state.role())
        .add_modifier(Modifier::BOLD);
    let used = canvas.put(r.x + 1, r.y, " ", border, 1);
    let mut x = r.x + 1 + i32::try_from(used).unwrap_or(0);
    let mut left = room;
    let mut put = |canvas: &mut Canvas<'_>, s: &str, style: Style, left: &mut usize| {
        let w = canvas.put(x, r.y, s, style, *left);
        x += i32::try_from(w).unwrap_or(0);
        *left = left.saturating_sub(w);
    };
    if let Some((icon, role)) = &b.content.icon {
        put(canvas, &format!("{icon} "), theme.style(*role), &mut left);
    }
    let kind_box = matches!(b.content.state, crate::scene::content::BoxState::Kind(_))
        && !crate::faults::active(crate::faults::TuiFault::FlowMarksInKindColour);
    if kind_box {
        // A data-flow box: every mark in the colour the legend gives it (the frame has the
        // kind's colour).
        for (glyph, role) in b.content.mark.parts() {
            put(
                canvas,
                glyph,
                theme.style(role).add_modifier(Modifier::BOLD),
                &mut left,
            );
        }
    } else {
        let mark = b.content.mark.glyph();
        if !mark.is_empty() {
            put(canvas, mark, mark_style, &mut left);
        }
    }
    let badge = b.content.badge.as_ref().map(|t| format!(" {t}"));
    let badge_w = badge.as_ref().map_or(0, |t| text::width(t));
    let text_room = if badge_w <= left.saturating_sub(1) {
        left - badge_w
    } else {
        left
    };
    let title = text::truncate(&b.content.title, text_room);
    put(canvas, &title, title_style, &mut left);
    if let Some(badge) = &badge {
        put(canvas, badge, theme.style(Role::Accent), &mut left);
    }
    canvas.put(x, r.y, " ", border, 1);
    // Time on the bottom border.
    if let Some(label) = crate::scene::time_label(&b.content) {
        let w = i32::try_from(text::width(&label)).unwrap_or(0);
        if w + 2 <= r.w {
            canvas.put(
                r.right() - 1 - w,
                r.bottom() - 1,
                &label,
                theme.style(Role::Dim),
                usize::try_from(w).unwrap_or(0),
            );
        }
    }
    // Rows.
    for (i, row) in b.content.rows.iter().enumerate() {
        let y0 = b.row_y(i);
        for (k, l) in row.lines.iter().enumerate() {
            let y = y0 + i32::try_from(k).unwrap_or(0);
            canvas.put_line(
                theme,
                r.x + 2,
                y,
                l,
                inner_w.saturating_sub(2),
                Style::default(),
            );
        }
    }
}

/// Draws `scene` through `camera` into `area` with `selection` highlighted; returns the click
/// targets of the visible rows.
pub fn draw_scene_at(
    scene: &Scene,
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    camera: (i32, i32),
    selection: Option<RowRef>,
) -> Vec<ClickTarget> {
    let mut targets = Vec::new();
    let mut canvas = Canvas::new(buf, area, camera);
    let edge = theme.style(Role::Edge);
    for (x, y, g) in scene.edges.cells() {
        let mut tmp = [0u8; 4];
        canvas.put(x, y, g.encode_utf8(&mut tmp), edge, 1);
    }
    for b in &scene.boxes {
        draw_box(&mut canvas, theme, b);
    }
    for a in &scene.edges.attaches {
        let mut tmp = [0u8; 4];
        let role = scene
            .box_of(a.node)
            .map_or(Role::Edge, |b| b.content.state.role());
        canvas.put(
            a.x,
            a.y,
            a.glyph.encode_utf8(&mut tmp),
            theme.style(role),
            1,
        );
    }
    for l in &scene.labels {
        canvas.put_line(theme, l.x, l.y, &l.line, 40, Style::default());
    }
    if let Some((x, y)) = scene.orphan_label {
        canvas.put(
            x,
            y - crate::scene::layout::ORPHAN_LABEL_ROWS,
            "unattached steps",
            theme.style(Role::Dim),
            30,
        );
    }
    if let Some(sel) = selection {
        if let Some(region) = scene.region_of(sel) {
            canvas.patch(region.rect, theme.selection().add_modifier(Modifier::BOLD));
        }
    }
    for region in &scene.regions {
        if let Some(r) = canvas.clip(region.rect) {
            targets.push(ClickTarget {
                area: r,
                action: ClickAction::SelectRow(RowRef {
                    node: region.node,
                    row: region.row,
                }),
            });
        }
    }
    // Scroll indicators where the scene continues beyond the view.
    let b = scene.bounds;
    let (cx, cy) = camera;
    let (w, h) = (i32::from(area.width), i32::from(area.height));
    let dim = Role::Dim;
    if area.width > 0 && area.height > 0 {
        let mid_x = area.x + area.width / 2;
        let mid_y = area.y + area.height / 2;
        if b.y < cy {
            put_text(buf, theme, mid_x, area.y, "▲", dim, 1);
        }
        if b.bottom() > cy + h {
            put_text(buf, theme, mid_x, area.y + area.height - 1, "▼", dim, 1);
        }
        if b.x < cx {
            put_text(buf, theme, area.x, mid_y, "◀", dim, 1);
        }
        if b.right() > cx + w {
            put_text(buf, theme, area.x + area.width - 1, mid_y, "▶", dim, 1);
        }
        // Edge labels the router found no free cell for are counted, never silently gone.
        if scene.labels_dropped > 0 {
            let note = dropped_labels_text(scene.labels_dropped);
            put_text(
                buf,
                theme,
                area.x,
                area.y + area.height - 1,
                &note,
                dim,
                area.width.saturating_sub(1),
            );
        }
    }
    targets
}

/// The note of a scene with edge labels that found no free cell.
pub fn dropped_labels_text(n: usize) -> String {
    format!(
        "{} not shown: no free cell beside {}",
        crate::text::count(n, "edge label"),
        if n == 1 { "its line" } else { "their lines" }
    )
}

/// Draws the model's scene in `area`.
pub fn draw_scene(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    targets: &mut Vec<ClickTarget>,
) {
    let Some(scene) = &model.scene else {
        return;
    };
    let g = model.graph();
    targets.extend(draw_scene_at(
        scene,
        theme,
        buf,
        area,
        g.camera,
        g.selection,
    ));
}
