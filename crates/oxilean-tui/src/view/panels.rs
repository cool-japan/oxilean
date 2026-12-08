//! What the modes show when there is no proof DAG to draw: a declaration without a trace (with
//! the named reason and its diagnostics), a cursor outside every declaration or in a command
//! that did not parse (with the parser's error). Never an empty panel without a reason. (Modes 4
//! and 5 without a graph: [`super::flow`].)

use super::frame::{status_mark, status_name};
use super::{centered, put_line, wrap_line};
use crate::model::Model;
use crate::scene::content::{Line, Seg};
use crate::state::{diagnostic_row, untraced_text};
use crate::theme::{Role, Theme};
use oxilean_infoview::protocol::{CursorPlace, ProofState};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line as TLine;
use ratatui::widgets::{Block, BorderType, Widget};

/// The lines explaining what is (not) shown for the snapshot's declaration.
pub fn without_trace_lines(model: &Model) -> (String, Vec<Line>) {
    let Some(snap) = &model.snapshot else {
        return ("No snapshot".to_string(), Vec::new());
    };
    let Some(block) = &snap.block else {
        if let Some(u) = &snap.unparsed {
            // The cursor is in a command the parser could not read: say so, with its error.
            let lines: Vec<Line> = vec![
                vec![Seg::new(
                    format!(
                        "The cursor is in a command that did not parse ({}).",
                        super::flow::line_span(&u.range)
                    ),
                    Role::Plain,
                )],
                Vec::new(),
                vec![Seg::new("Parse error:", Role::Title)],
                vec![Seg::new(u.message.clone(), Role::Error)],
            ];
            return ("Not parsed".to_string(), lines);
        }
        let mut lines: Vec<Line> = vec![vec![Seg::new(
            match snap.at {
                CursorPlace::BeforeFirstDeclaration => {
                    "The cursor is before the first declaration of the file."
                }
                _ => "The cursor is in no declaration.",
            },
            Role::Plain,
        )]];
        lines.push(vec![Seg::new(
            "Move it into a declaration (n / N / f).",
            Role::Dim,
        )]);
        if !snap.diagnostics_here.is_empty() {
            lines.push(Vec::new());
            lines.push(vec![Seg::new("Here:", Role::Title)]);
            lines.extend(snap.diagnostics_here.iter().map(|d| diagnostic_row(d).line));
        }
        return ("No declaration".to_string(), lines);
    };
    let name = super::flow::shown_name(block.name.as_deref(), &block.range);
    let (mark, role) = status_mark(&block.status);
    let mut lines: Vec<Line> = Vec::new();
    if let Some(u) = &snap.unparsed {
        // The rest of a command whose start the parser read as this declaration.
        lines.push(vec![Seg::new(
            format!(
                "The cursor is in the rest of a command that did not parse ({}); the parser read its start as the declaration below.",
                super::flow::line_span(&u.range)
            ),
            Role::Plain,
        )]);
        lines.push(vec![Seg::new("Parse error:", Role::Title)]);
        lines.push(vec![Seg::new(u.message.clone(), Role::Error)]);
        lines.push(Vec::new());
    }
    lines.push(vec![
        Seg::new(format!("{} ", block.keyword), Role::Accent),
        Seg::new(name, Role::Title),
        Seg::new(format!("   {mark} {}", status_name(&block.status)), role),
    ]);
    lines.push(Vec::new());
    match &block.proof {
        ProofState::Untraced { reason } => {
            let (why, cause) = untraced_text(reason);
            lines.push(vec![
                Seg::new("No tactic trace. ", Role::Warning),
                Seg::new(why, Role::Plain),
            ]);
            if let Some(d) = cause {
                lines.push(Vec::new());
                lines.push(vec![Seg::new("First error:", Role::Title)]);
                lines.push(diagnostic_row(d).line);
            }
        }
        ProofState::Traced { .. } => {
            lines.push(vec![Seg::new(
                "This mode shows tactic proofs; this declaration's proof is traced (see modes 1-3).",
                Role::Plain,
            )]);
        }
        // Unknown, or a state of a newer protocol crate.
        _ => {
            lines.push(vec![Seg::new(
                "The proof state of this declaration is of a kind this oxilean-tui does not know (the server is newer); nothing is shown for it.",
                Role::Warning,
            )]);
        }
    }
    if let Some(h) = super::flow::content_hint(model) {
        lines.push(Vec::new());
        lines.push(vec![Seg::new(format!("▸ {h}"), Role::Accent)]);
    }
    let others: Vec<_> = block.diagnostics.iter().collect();
    if !others.is_empty() {
        lines.push(Vec::new());
        lines.push(vec![Seg::new(
            format!("Diagnostics of the declaration ({}):", others.len()),
            Role::Title,
        )]);
        lines.extend(others.iter().map(|d| diagnostic_row(d).line));
    }
    ("No tactic trace".to_string(), lines)
}

/// Draws a centred bordered panel of `lines` titled `title`.
pub fn draw_panel(
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    title: &str,
    lines: &[Line],
    accent: Role,
) {
    let width = area.width.saturating_sub(6).min(110);
    let inner_w = usize::from(width.saturating_sub(4)).max(1);
    let wrapped: Vec<Line> = lines
        .iter()
        .flat_map(|l| wrap_line(l, inner_w, 2))
        .collect();
    let height = u16::try_from(wrapped.len() + 4).unwrap_or(u16::MAX);
    let r = centered(area, width, height);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(accent))
        .title_top(TLine::from(format!(" {title} ")).style(theme.style(accent)));
    let inner = block.inner(r);
    block.render(r, buf);
    for (i, l) in wrapped.iter().enumerate() {
        let y = inner.y + 1 + u16::try_from(i).unwrap_or(0);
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

/// Draws the panel of a declaration without a trace (or of a cursor outside every
/// declaration).
pub fn draw_without_trace(model: &Model, theme: &Theme, buf: &mut Buffer, area: Rect) {
    let (title, lines) = without_trace_lines(model);
    draw_panel(theme, buf, area, &title, &lines, Role::Warning);
}
