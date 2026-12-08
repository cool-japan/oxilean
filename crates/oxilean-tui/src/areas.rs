//! The frame's areas, computed from the model and the terminal size. Both the view (to draw)
//! and the update (to know the size of the tableau's viewport for the camera) use this one
//! function, so they agree.

use crate::model::{Connection, Model};
use crate::text;
use ratatui::layout::Rect;

/// Where each part of the main frame goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Areas {
    /// The bordered frame (all rows but the status bar).
    pub frame: Rect,
    /// The error banner, when there is an error to show.
    pub banner: Option<Rect>,
    /// The input pane (parameters), when on.
    pub input: Option<Rect>,
    /// The header of the data-flow graph (mode 4 with a graph): what the graph is of, the
    /// elaborated header of the declaration, the errors outside every node.
    pub graph_header: Option<Rect>,
    /// The notice above a traced proof (modes 1-3) when the cursor is in the rest of a command
    /// that did not parse, whose start the parser read as the declaration shown.
    pub unparsed_notice: Option<Rect>,
    /// The mode's area (in mode 4 with a graph: the graph's viewport, below its header).
    pub main: Rect,
    /// The output pane (type), when on.
    pub output: Option<Rect>,
    /// The diagnostics pane, when on.
    pub diagnostics: Option<Rect>,
    /// The status bar (the last row).
    pub status: Rect,
}

/// The text of the error banner, when one is shown: a server or protocol error, or a lost
/// connection while a snapshot is still shown.
pub fn banner_text(model: &Model) -> Option<String> {
    if let Some(e) = &model.server_error {
        return Some(e.clone());
    }
    match &model.connection {
        Connection::Lost { reason, .. } if model.snapshot.is_some() && model.link_note.is_some() => {
            Some(format!(
                "connection lost ({reason}): {}. The view below is the last one received.",
                model.link_note.as_deref().unwrap_or_default()
            ))
        }
        Connection::Lost {
            reason, attempt, ..
        } if model.snapshot.is_some() => Some(format!(
            "connection lost ({reason}); reconnecting (attempt {attempt}). The view below is the last one received."
        )),
        _ => None,
    }
}

/// The text of the notice above a traced proof in modes 1-3, when the cursor is in the rest of
/// a command that did not parse (the snapshot has a block and `unparsed`): the parser read the
/// start of the command as the declaration shown, and the rest is its parse error. (Without a
/// trace the panel says it; modes 4 and 5 say it in their slots.)
pub fn unparsed_notice(model: &Model) -> Option<String> {
    use crate::model::DisplayMode;
    let snap = model.snapshot.as_ref()?;
    let u = snap.unparsed.as_ref()?;
    snap.block.as_ref()?;
    model.traced()?;
    if !matches!(
        model.mode,
        DisplayMode::Compact | DisplayMode::Tableau | DisplayMode::Tree
    ) {
        return None;
    }
    Some(format!(
        "✗ The cursor is in the rest of a command that did not parse ({}); the parser read its start as the declaration below. Parse error: {}",
        crate::view::flow::line_span(&u.range),
        text::first_line(&u.message)
    ))
}

fn take_top(area: &mut Rect, h: u16) -> Rect {
    let h = h.min(area.height);
    let top = Rect::new(area.x, area.y, area.width, h);
    area.y += h;
    area.height -= h;
    top
}

fn take_bottom(area: &mut Rect, h: u16) -> Rect {
    let h = h.min(area.height);
    area.height -= h;
    Rect::new(area.x, area.y + area.height, area.width, h)
}

/// The number of diagnostics in the pane (the file's).
pub fn diagnostics_count(model: &Model) -> usize {
    model.diagnostics.as_ref().map_or(0, |(_, _, d)| d.len())
}

/// The areas of the main frame for `model` (see [`Areas`]).
pub fn areas(model: &Model) -> Areas {
    let (w, h) = model.size;
    let status = Rect::new(0, h.saturating_sub(1), w, h.min(1));
    let frame = Rect::new(0, 0, w, h.saturating_sub(1));
    let mut inner = Rect::new(
        frame.x.saturating_add(1),
        frame.y.saturating_add(1),
        frame.width.saturating_sub(2),
        frame.height.saturating_sub(2),
    );
    let banner = banner_text(model).map(|t| {
        let lines = text::wrap(&t, usize::from(inner.width.saturating_sub(4)).max(1), 0).len();
        let hh = u16::try_from(lines + 2).unwrap_or(u16::MAX).min(6);
        take_top(&mut inner, hh)
    });
    let has_block = model.snapshot.as_ref().is_some_and(|s| s.block.is_some());
    let input = (model.show_input && has_block).then(|| take_top(&mut inner, 3));
    let diagnostics = model.show_diagnostics.then(|| {
        let n = u16::try_from(diagnostics_count(model).max(1) + 2).unwrap_or(u16::MAX);
        let cap = (inner.height / 3).max(3);
        take_bottom(&mut inner, n.min(cap))
    });
    let output = (model.show_output && has_block).then(|| {
        let max = (inner.height / 4).max(3);
        take_bottom(&mut inner, max.min(4))
    });
    let graph_header = crate::view::flow::header_height(model).map(|h| take_top(&mut inner, h));
    let unparsed_notice = unparsed_notice(model).map(|t| {
        let lines = text::wrap(&t, usize::from(inner.width.saturating_sub(2)).max(1), 2).len();
        let hh = u16::try_from(lines).unwrap_or(u16::MAX).min(4);
        take_top(&mut inner, hh)
    });
    Areas {
        frame,
        banner,
        input,
        graph_header,
        unparsed_notice,
        main: inner,
        output,
        diagnostics,
        status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    #[test]
    fn panes_take_rows_from_the_main_area() {
        let mut m = Model::new(
            Source::Standalone {
                file: "a.lean".into(),
            },
            (140, 45),
        );
        let plain = areas(&m);
        assert_eq!(plain.status, Rect::new(0, 44, 140, 1));
        assert_eq!(plain.main, Rect::new(1, 1, 138, 42));
        m.show_diagnostics = true;
        m.server_error = Some("boom".into());
        let a = areas(&m);
        let banner = a.banner.expect("banner");
        let diag = a.diagnostics.expect("diagnostics");
        assert_eq!(banner.y, 1);
        assert_eq!(a.main.y, banner.bottom());
        assert_eq!(a.main.bottom(), diag.y);
        assert!(a.main.height < plain.main.height);
    }
}
