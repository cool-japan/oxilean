//! The frame around the mode: titles, the cursor and follow state on the bottom border, the
//! status bar, the error banner, and the input, output and diagnostics panes.

use super::{put_line, put_text, wrap_line};
use crate::areas::{banner_text, Areas};
use crate::keys::status_items;
use crate::model::{ClickAction, ClickTarget, Model};
use crate::scene::content::{Line, Seg};
use crate::state::{diagnostic_row, place};
use crate::text;
use crate::theme::{Role, Theme};
use oxilean_infoview::protocol::{
    BinderKind, Block as DeclBlock, CursorSource, DeclStatus, ElaboratedSignature, Severity,
};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line as TLine, Span};
use ratatui::widgets::{Block, BorderType, Widget};

/// The name of a declaration status: the words of section 6 of the round-3 design (the
/// vocabulary), each a claim that holds whenever it is shown:
///
/// - `checked`: elaborated in full and accepted by OxiLean's kernel.
/// - `admitted (…)`, with the reasons `term failed` (a certified error in a term of a tactic
///   block), `not built yet` (a term OxiLean does not elaborate), `sorry` (the text has
///   `sorry`), `proof failed` (a certified failed step or unsolved goals), `unsupported step` (a
///   block stopped at a step OxiLean does not run or could not check), `no proof term` (every
///   step ran, the kernel did not check the proof).
/// - `elaborated` (the kernel was not asked), `elaboration error` (every error shown is
///   certified), `unsupported` (OxiLean could not elaborate it; the user's text may be right),
///   `kernel error` (kept for the protocol), `command` (it declares nothing), `not reached`.
pub fn status_name(status: &DeclStatus) -> String {
    match status {
        DeclStatus::Checked => "checked".to_string(),
        DeclStatus::Admitted {
            user_sorry,
            proof_failed,
            without_term,
            elab_error,
            unimplemented,
            unsupported_tactic,
        } => {
            let mut why = Vec::new();
            if *elab_error {
                why.push("term failed");
            }
            if *unimplemented {
                why.push("not built yet");
            }
            if *user_sorry {
                why.push("sorry");
            }
            if *proof_failed {
                why.push("proof failed");
            }
            if *unsupported_tactic {
                why.push("unsupported step");
            }
            if *without_term {
                why.push("no proof term");
            }
            format!("admitted ({})", why.join(", "))
        }
        DeclStatus::Elaborated => "elaborated".to_string(),
        DeclStatus::ElabError => "elaboration error".to_string(),
        DeclStatus::Unsupported => "unsupported".to_string(),
        DeclStatus::KernelError => "kernel error".to_string(),
        DeclStatus::NoDeclaration => "command".to_string(),
        DeclStatus::NotReached => "not reached".to_string(),
        // Unknown, or a status of a newer protocol crate.
        _ => "status unknown to this client".to_string(),
    }
}

/// The glyph and role of a declaration status (outline, title).
pub fn status_mark(status: &DeclStatus) -> (&'static str, Role) {
    match status {
        DeclStatus::Checked => ("✓", Role::Complete),
        DeclStatus::Admitted {
            proof_failed,
            elab_error,
            unsupported_tactic,
            ..
        } => {
            if *proof_failed || *elab_error {
                ("◐", Role::Error)
            } else if *unsupported_tactic {
                // Not the user's error: what OxiLean does not implement yet.
                ("◐", Role::Unsupported)
            } else {
                ("◐", Role::Warning)
            }
        }
        DeclStatus::Elaborated => ("○", Role::Plain),
        DeclStatus::ElabError | DeclStatus::KernelError => ("✗", Role::Error),
        DeclStatus::Unsupported => ("⊘", Role::Unsupported),
        DeclStatus::NoDeclaration => ("·", Role::Dim),
        DeclStatus::NotReached => ("?", Role::Dim),
        _ => ("?", Role::Dim),
    }
}

/// The name of a cursor source.
pub fn source_name(source: CursorSource) -> &'static str {
    match source {
        CursorSource::Editor => "editor",
        CursorSource::EditorRequest => "editor request",
        CursorSource::Keyboard => "keyboard",
        CursorSource::Mouse => "mouse",
        CursorSource::CommandLine => "command line",
        CursorSource::CursorFile => "cursor file",
        CursorSource::Client => "infoview",
        _ => "unknown source",
    }
}

fn span(theme: &Theme, s: impl Into<String>, role: Role) -> Span<'static> {
    Span::styled(s.into(), theme.style(role))
}

/// Draws the frame's border and titles.
pub fn draw_frame(model: &Model, theme: &Theme, buf: &mut Buffer, a: &Areas) {
    let file = model
        .file_uri()
        .map(text::file_name_of_uri)
        .or_else(|| match &model.source {
            crate::model::Source::Standalone { file } => Some(file.clone()),
            crate::model::Source::Attach { .. } => None,
        })
        .unwrap_or_default();
    let mut left: Vec<Span<'static>> = vec![Span::raw(" ")];
    match model.snapshot.as_ref().and_then(|s| s.block.as_ref()) {
        Some(b) => {
            let (mark, role) = status_mark(&b.status);
            left.push(span(theme, b.keyword.clone(), Role::Accent));
            left.push(Span::raw(" "));
            left.push(span(
                theme,
                super::flow::shown_name(b.name.as_deref(), &b.range),
                Role::Title,
            ));
            left.push(Span::raw("  "));
            left.push(span(
                theme,
                format!("{mark} {}", status_name(&b.status)),
                role,
            ));
            if model
                .snapshot
                .as_ref()
                .is_some_and(|s| s.unparsed.is_some())
            {
                left.push(span(
                    theme,
                    "  ✗ rest of the command not parsed",
                    Role::Error,
                ));
            }
            left.push(span(theme, format!("  · {file} "), Role::Dim));
        }
        None if model
            .snapshot
            .as_ref()
            .is_some_and(|s| s.unparsed.is_some()) =>
        {
            let range = model
                .snapshot
                .as_ref()
                .and_then(|s| s.unparsed.as_ref())
                .map(|u| super::flow::line_span(&u.range))
                .unwrap_or_default();
            left.push(span(theme, "command not parsed", Role::Title));
            left.push(span(
                theme,
                format!(" ({range})  ✗ parse error"),
                Role::Error,
            ));
            left.push(span(theme, format!("  · {file} "), Role::Dim));
        }
        None => {
            left.push(span(theme, "oxilean-tui", Role::Title));
            if !file.is_empty() {
                left.push(span(theme, format!("  · {file} "), Role::Dim));
            } else {
                left.push(Span::raw(" "));
            }
        }
    }
    let right = TLine::from(vec![span(
        theme,
        format!(" {}/5 {} ", model.mode.number(), model.mode.name()),
        Role::Accent,
    )])
    .right_aligned();
    let cursor = match (&model.cursor, &model.snapshot) {
        (Some(c), _) => format!(
            " {}:{} {} ",
            c.position.line + 1,
            c.position.character + 1,
            source_name(c.source)
        ),
        (None, Some(s)) => format!(" {}:{} ", s.position.line + 1, s.position.character + 1),
        (None, None) => " no cursor ".to_string(),
    };
    let follow = if model.follow {
        "[follow] ".to_string()
    } else if model.holding {
        let at = model
            .held
            .cursor
            .as_ref()
            .map(|c| format!(" {}:{}", c.position.line + 1, c.position.character + 1))
            .unwrap_or_default();
        format!("[manual · held{at}] ")
    } else {
        "[manual] ".to_string()
    };
    let bottom_right = TLine::from(vec![
        span(theme, cursor, Role::Plain),
        span(
            theme,
            follow,
            if model.follow {
                Role::Complete
            } else {
                Role::Warning
            },
        ),
    ])
    .right_aligned();
    let mut info = Vec::new();
    if let Some(s) = &model.snapshot {
        info.push(format!("gen {}", s.generation));
        info.push(format!(
            "{} · {} · {}",
            text::count(s.file.decls, "decl"),
            text::count(s.file.errors, "error"),
            text::count(s.file.warnings, "warning")
        ));
    }
    if model.mode == crate::model::DisplayMode::Tableau {
        info.push(format!("zoom {}", model.tableau.zoom.name()));
        if model.tableau.flip {
            info.push("flipped".to_string());
        }
    }
    if model.mode == crate::model::DisplayMode::DataFlow {
        info.push(format!("zoom {}", model.flow.zoom.name()));
        info.push(
            if model.flow.flip {
                "bottom-up"
            } else {
                "top-down"
            }
            .to_string(),
        );
    }
    if model.timing {
        info.push("times on".to_string());
    }
    if let Some(f) = &model.followed {
        info.push(format!(
            "server pid {} · {}",
            f.pid(),
            text::truncate_left(&f.workspace_label(), 40)
        ));
    }
    let bottom_left = TLine::from(span(theme, format!(" {} ", info.join(" · ")), Role::Dim));
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(Role::Border))
        .title_top(TLine::from(left))
        .title_top(right)
        .title_bottom(bottom_left)
        .title_bottom(bottom_right)
        .render(a.frame, buf);
}

/// Draws the status bar: the flash message, or the key hints of the mode.
pub fn draw_status(model: &Model, theme: &Theme, buf: &mut Buffer, area: Rect) {
    if area.height == 0 {
        return;
    }
    let mut line: Line = Vec::new();
    if let Some(f) = &model.flash {
        line.push(Seg::new(format!(" {f}"), Role::Accent));
    } else if let Some(note) = &model.link_note {
        line.push(Seg::new(format!(" {note}"), Role::Warning));
    } else {
        // The mode never changes by itself: when it has nothing for the code under the cursor
        // and another mode has, the status bar says which.
        let hint = super::flow::content_hint(model);
        if let Some(h) = &hint {
            line.push(Seg::new(format!(" ▸ {h}"), Role::Accent));
        }
        for (i, (label, what)) in status_items(model.mode).iter().enumerate() {
            if i > 0 || hint.is_some() {
                line.push(Seg::new(" │ ", Role::Border));
            } else {
                line.push(Seg::new(" ", Role::Plain));
            }
            line.push(Seg::new(label.clone(), Role::Accent));
            line.push(Seg::new(format!(" {what}"), Role::Dim));
        }
    }
    put_line(
        buf,
        theme,
        area.x,
        area.y,
        &line,
        area.width,
        Style::default(),
    );
}

/// Draws the error banner.
pub fn draw_banner(model: &Model, theme: &Theme, buf: &mut Buffer, area: Rect) {
    let Some(textual) = banner_text(model) else {
        return;
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(Role::Error))
        .title_top(TLine::from(span(theme, " Error ", Role::Error)))
        .title_top(TLine::from(span(theme, " Esc dismiss · y copy ", Role::Dim)).right_aligned());
    let inner = block.inner(area);
    block.render(area, buf);
    let lines = text::wrap(
        &textual,
        usize::from(inner.width.saturating_sub(2)).max(1),
        0,
    );
    for (i, l) in lines.iter().take(usize::from(inner.height)).enumerate() {
        let y = inner.y + u16::try_from(i).unwrap_or(0);
        put_text(
            buf,
            theme,
            inner.x + 1,
            y,
            l,
            Role::Error,
            inner.width.saturating_sub(1),
        );
    }
}

/// Which header the input and output panes show (the pane title says it): the elaborated one
/// where the elaborator produced it, else the written one.
fn header_source(b: &DeclBlock) -> &'static str {
    match &b.signature.elaborated {
        Some(ElaboratedSignature::Elaborated { .. }) => "elaborated",
        Some(ElaboratedSignature::NotElaborated { .. }) => "as written: header not elaborated",
        Some(_) => "as written: header state unknown to this client",
        None => "as written",
    }
}

/// The parameters the input pane shows: `(brackets, name, type)`.
fn input_chips(b: &DeclBlock) -> Vec<(&'static str, &'static str, String, Option<String>)> {
    let brackets = |kind: BinderKind| match kind {
        BinderKind::Explicit => ("(", ")"),
        BinderKind::Implicit => ("{", "}"),
        BinderKind::Instance => ("[", "]"),
        BinderKind::StrictImplicit => ("⦃", "⦄"),
        // A binder kind of a newer server (Unknown, or a variant of a newer protocol crate):
        // the name and type without brackets.
        _ => ("", ""),
    };
    if let Some(ElaboratedSignature::Elaborated { binders, .. }) = &b.signature.elaborated {
        return binders
            .iter()
            .map(|e| {
                let kind = b
                    .signature
                    .binders
                    .iter()
                    .find(|w| w.name.split_whitespace().any(|n| n == e.name))
                    .map_or(BinderKind::Explicit, |w| w.binder);
                let (open, close) = brackets(kind);
                (open, close, e.name.clone(), Some(e.ty.clone()))
            })
            .collect();
    }
    b.signature
        .binders
        .iter()
        .map(|w| {
            let (open, close) = brackets(w.binder);
            (open, close, w.name.clone(), w.ty.clone())
        })
        .collect()
}

/// Draws the input pane: the declaration's parameters as chips, elaborated where the
/// elaborator produced the header (the title says which).
pub fn draw_input(model: &Model, theme: &Theme, buf: &mut Buffer, area: Rect) {
    let Some(b) = model.snapshot.as_ref().and_then(|s| s.block.as_ref()) else {
        return;
    };
    let source = header_source(b);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(Role::Border))
        .title_top(TLine::from(vec![
            span(theme, " Input ", Role::Title),
            span(theme, format!("· {source} "), Role::Dim),
        ]));
    let inner = block.inner(area);
    block.render(area, buf);
    if inner.height == 0 {
        return;
    }
    let chips = input_chips(b);
    if chips.is_empty() {
        put_text(
            buf,
            theme,
            inner.x + 1,
            inner.y,
            "(no parameters)",
            Role::Dim,
            inner.width,
        );
        return;
    }
    let mut x = inner.x + 1;
    let end = inner.x + inner.width;
    for (i, (open, close, name, ty)) in chips.iter().enumerate() {
        let chip = match ty {
            Some(t) => format!(" {open}{name} : {t}{close} "),
            None => format!(" {open}{name}{close} "),
        };
        let rest = chips.len() - i;
        let more = format!(" +{rest}");
        let w = u16::try_from(text::width(&chip)).unwrap_or(u16::MAX);
        let more_w = u16::try_from(text::width(&more)).unwrap_or(0);
        if x + w + more_w > end && rest > 1 || x + w > end {
            put_text(
                buf,
                theme,
                x,
                inner.y,
                &more,
                Role::Dim,
                end.saturating_sub(x),
            );
            return;
        }
        put_text(buf, theme, x, inner.y, &chip, Role::Chip, end - x);
        x += w + 1;
    }
}

/// Draws the output pane: the declaration's type, elaborated where the elaborator produced the
/// header; when it stopped in the header, the written type and the elaborator's error.
pub fn draw_output(model: &Model, theme: &Theme, buf: &mut Buffer, area: Rect) {
    let Some(b) = model.snapshot.as_ref().and_then(|s| s.block.as_ref()) else {
        return;
    };
    let source = header_source(b);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(Role::Border))
        .title_top(TLine::from(vec![
            span(theme, " Output ", Role::Title),
            span(theme, format!("· {source} "), Role::Dim),
        ]));
    let inner = block.inner(area);
    block.render(area, buf);
    let ty = match &b.signature.elaborated {
        Some(ElaboratedSignature::Elaborated { ty, .. }) => ty.as_ref(),
        _ => b.signature.ty.as_ref(),
    };
    let mut line: Line = match ty {
        Some(t) => vec![
            Seg::new("⊢ ", Role::Separator),
            Seg::new(t.clone(), Role::Goal),
        ],
        None => vec![Seg::new("(no type written)", Role::Dim)],
    };
    if let Some(ElaboratedSignature::NotElaborated { cause }) = &b.signature.elaborated {
        line.push(Seg::new("   ⊘ ", Role::Unsupported));
        line.push(Seg::new(cause.clone(), Role::Dim));
    }
    let lines = wrap_line(&line, usize::from(inner.width.saturating_sub(2)).max(1), 2);
    for (i, l) in lines.iter().take(usize::from(inner.height)).enumerate() {
        let y = inner.y + u16::try_from(i).unwrap_or(0);
        put_line(
            buf,
            theme,
            inner.x + 1,
            y,
            l,
            inner.width.saturating_sub(1),
            Style::default(),
        );
    }
}

/// Draws the diagnostics pane: every diagnostic of the file, the ones of the shown declaration
/// marked; a click shows the full message.
pub fn draw_diagnostics(
    model: &Model,
    theme: &Theme,
    buf: &mut Buffer,
    area: Rect,
    targets: &mut Vec<ClickTarget>,
) {
    let items = model
        .diagnostics
        .as_ref()
        .map(|(_, _, d)| d.as_slice())
        .unwrap_or(&[]);
    let errors = items
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let information = items
        .iter()
        .filter(|d| d.severity == Severity::Information)
        .count();
    // Information messages (the answer of `#check`, a `#`-command OxiLean does not run) are
    // neither errors nor warnings: named only when there are some.
    let information_text = if information == 0 {
        String::new()
    } else {
        format!(", {information} information")
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(Role::Border))
        .title_top(TLine::from(span(
            theme,
            format!(
                " Diagnostics: {}, {}{information_text} ",
                text::count(errors, "error"),
                text::count(items.len() - errors - information, "warning")
            ),
            Role::Title,
        )));
    let inner = block.inner(area);
    block.render(area, buf);
    if items.is_empty() {
        put_text(
            buf,
            theme,
            inner.x + 1,
            inner.y,
            "(none)",
            Role::Dim,
            inner.width,
        );
        return;
    }
    let shown_decl = model
        .snapshot
        .as_ref()
        .and_then(|s| s.block.as_ref())
        .map(|b| b.decl);
    for (i, d) in items.iter().take(usize::from(inner.height)).enumerate() {
        let y = inner.y + u16::try_from(i).unwrap_or(0);
        let mine = d.decl.is_some() && d.decl == shown_decl;
        let mut line: Line = vec![Seg::new(if mine { "▸ " } else { "  " }, Role::Accent)];
        line.push(Seg::new(format!("{:>7} ", place(d)), Role::Dim));
        // One line per diagnostic (its first line and place); a click opens the whole message.
        line.extend(diagnostic_row(d).line.into_iter().take(2));
        put_line(buf, theme, inner.x, y, &line, inner.width, Style::default());
        targets.push(ClickTarget {
            area: Rect::new(inner.x, y, inner.width, 1),
            action: ClickAction::ShowMessage {
                title: format!("{} at {}", crate::state::stage_name(d.stage), place(d)),
                text: d.message.clone(),
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `admitted` status with only the reason `which` set.
    fn admitted(which: &str) -> DeclStatus {
        DeclStatus::Admitted {
            user_sorry: which == "user_sorry",
            proof_failed: which == "proof_failed",
            without_term: which == "without_term",
            elab_error: which == "elab_error",
            unimplemented: which == "unimplemented",
            unsupported_tactic: which == "unsupported_tactic",
        }
    }

    #[test]
    fn checked_is_named_checked() {
        assert_eq!(status_name(&DeclStatus::Checked), "checked");
        assert_eq!(status_mark(&DeclStatus::Checked), ("✓", Role::Complete));
    }

    #[test]
    fn admitted_without_a_proof_term_is_named() {
        let s = admitted("without_term");
        assert_eq!(status_name(&s), "admitted (no proof term)");
        assert_eq!(status_mark(&s), ("◐", Role::Warning));
    }

    #[test]
    fn admitted_with_sorry_is_named() {
        let s = admitted("user_sorry");
        assert_eq!(status_name(&s), "admitted (sorry)");
        assert_eq!(status_mark(&s), ("◐", Role::Warning));
    }

    #[test]
    fn admitted_with_a_failed_proof_is_named() {
        let s = admitted("proof_failed");
        assert_eq!(status_name(&s), "admitted (proof failed)");
        assert_eq!(status_mark(&s), ("◐", Role::Error));
    }

    #[test]
    fn admitted_with_a_failed_term_is_named() {
        let s = admitted("elab_error");
        assert_eq!(status_name(&s), "admitted (term failed)");
        assert_eq!(status_mark(&s), ("◐", Role::Error));
    }

    #[test]
    fn admitted_with_a_part_not_built_is_named() {
        let s = admitted("unimplemented");
        assert_eq!(status_name(&s), "admitted (not built yet)");
        assert_eq!(status_mark(&s), ("◐", Role::Warning));
    }

    /// Section 6 of the design: the word is "unsupported step" (a step OxiLean does not run or
    /// could not check), not "unsupported tactic".
    #[test]
    fn admitted_at_an_unsupported_step_is_named() {
        let s = admitted("unsupported_tactic");
        assert_eq!(status_name(&s), "admitted (unsupported step)");
        assert_eq!(status_mark(&s), ("◐", Role::Unsupported));
    }

    #[test]
    fn admitted_with_several_reasons_names_each() {
        let s = DeclStatus::Admitted {
            user_sorry: true,
            proof_failed: false,
            without_term: true,
            elab_error: false,
            unimplemented: false,
            unsupported_tactic: true,
        };
        assert_eq!(
            status_name(&s),
            "admitted (sorry, unsupported step, no proof term)"
        );
    }

    #[test]
    fn elaborated_is_named_elaborated() {
        assert_eq!(status_name(&DeclStatus::Elaborated), "elaborated");
        assert_eq!(status_mark(&DeclStatus::Elaborated), ("○", Role::Plain));
    }

    #[test]
    fn an_elaboration_error_is_named() {
        assert_eq!(status_name(&DeclStatus::ElabError), "elaboration error");
        assert_eq!(status_mark(&DeclStatus::ElabError), ("✗", Role::Error));
    }

    #[test]
    fn unsupported_is_named_unsupported() {
        assert_eq!(status_name(&DeclStatus::Unsupported), "unsupported");
        assert_eq!(
            status_mark(&DeclStatus::Unsupported),
            ("⊘", Role::Unsupported)
        );
    }

    #[test]
    fn a_kernel_error_is_named() {
        assert_eq!(status_name(&DeclStatus::KernelError), "kernel error");
        assert_eq!(status_mark(&DeclStatus::KernelError), ("✗", Role::Error));
    }

    #[test]
    fn a_command_is_named_command() {
        assert_eq!(status_name(&DeclStatus::NoDeclaration), "command");
        assert_eq!(status_mark(&DeclStatus::NoDeclaration), ("·", Role::Dim));
    }

    #[test]
    fn not_reached_is_named() {
        assert_eq!(status_name(&DeclStatus::NotReached), "not reached");
        assert_eq!(status_mark(&DeclStatus::NotReached), ("?", Role::Dim));
    }

    #[test]
    fn a_status_of_a_newer_server_is_named_unknown() {
        assert_eq!(
            status_name(&DeclStatus::Unknown),
            "status unknown to this client"
        );
        assert_eq!(status_mark(&DeclStatus::Unknown), ("?", Role::Dim));
    }

    #[test]
    fn sources_have_names() {
        assert_eq!(source_name(CursorSource::CursorFile), "cursor file");
    }
}
