//! The connection hints: what the TUI shows before it has a snapshot (searching, no server,
//! awaiting the cursor, elaborating), with advice for the editor in use.

use super::{centered, put_text};
use crate::model::{Connection, Model, Source};
use crate::text;
use crate::theme::{Role, Theme};
use oxilean_infoview::protocol::Mode;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line as TLine;
use ratatui::widgets::{Block, BorderType, Widget};

/// What the advice says for an editor (matched on the editor name the server reports).
pub fn editor_advice(editor: Option<&str>) -> Vec<String> {
    let name = editor.unwrap_or("").to_ascii_lowercase();
    let generic = "Requests that carry a position (hover, completion, code actions, highlights) move the cursor too.".to_string();
    if name.contains("code") || name.contains("codium") {
        vec![
            "VS Code: the OxiLean extension reports the cursor with the `oxilean/cursorMoved` notification when the selection changes.".to_string(),
            "Click into a .lean file or move the cursor there.".to_string(),
            generic,
        ]
    } else if name.contains("vim") {
        vec![
            "Neovim: send `oxilean/cursorMoved` from a CursorMoved autocmd (see the OxiLean editor setup notes),".to_string(),
            "or hover with K: a hover request moves the cursor too.".to_string(),
        ]
    } else if name.contains("helix") {
        vec![
            "Helix: hover with `space k`; the hover request moves the cursor.".to_string(),
            generic,
        ]
    } else if name.contains("emacs") || name.contains("eglot") {
        vec![
            "Emacs (eglot / lsp-mode): turn on eldoc hovers, or send `oxilean/cursorMoved` from post-command-hook.".to_string(),
            generic,
        ]
    } else if name.contains("zed") {
        vec![
            "Zed: hover over a tactic; the hover request moves the cursor.".to_string(),
            generic,
        ]
    } else {
        vec![
            "Move the cursor in a .lean file. Editors with the OxiLean extension send `oxilean/cursorMoved`.".to_string(),
            generic,
        ]
    }
}

/// The title and lines of the hint for `model`.
pub fn hint_lines(model: &Model) -> (String, Vec<String>) {
    match (&model.source, &model.connection) {
        (Source::Standalone { file }, Connection::Searching { last_error, .. }) => {
            let mut lines = vec![format!("Opening {file} and elaborating it…")];
            if let Some(e) = last_error {
                lines.push(String::new());
                lines.push(format!("Problem: {e}"));
            }
            ("Starting".to_string(), lines)
        }
        (
            Source::Attach { endpoint },
            Connection::Searching {
                attempt,
                last_error,
            },
        ) => {
            let mut lines = vec![
                format!("Looking for the side channel of `oxilean lsp` at {endpoint}."),
                String::new(),
            ];
            match last_error {
                Some(e) => {
                    lines.push(format!("No server yet (attempt {attempt}): {e}"));
                    lines.push(String::new());
                    lines.push(
                        "Start the language server from your editor (it runs `oxilean lsp`),"
                            .to_string(),
                    );
                    lines.push("or name the endpoint: `oxilean-tui --attach 127.0.0.1:PORT` or `--attach unix:PATH`.".to_string());
                }
                None => lines.push("Connecting…".to_string()),
            }
            ("Searching".to_string(), lines)
        }
        (
            _,
            Connection::Lost {
                reason,
                attempt,
                file_uri,
            },
        ) => {
            let file = file_uri
                .as_deref()
                .map(text::file_name_of_uri)
                .unwrap_or_else(|| "the file".to_string());
            (
                "Server stopped".to_string(),
                vec![
                    format!("The server for {file} stopped: {reason}."),
                    format!("Reconnecting (attempt {attempt}); the view comes back when it does."),
                ],
            )
        }
        (
            _,
            Connection::Connected {
                server,
                mode,
                file_uri,
                editor,
            },
        ) => {
            let file = file_uri
                .as_deref()
                .map(text::file_name_of_uri)
                .unwrap_or_else(|| "no file yet".to_string());
            match mode {
                Mode::Standalone => (
                    "Elaborating".to_string(),
                    vec![format!(
                        "{} {} is elaborating {file}…",
                        server.name, server.version
                    )],
                ),
                Mode::Lsp => {
                    let mut lines = Vec::new();
                    if let Some(closed) = &model.closed_file {
                        lines.push(format!(
                            "The editor closed {}; its goals are no longer shown.",
                            text::file_name_of_uri(closed)
                        ));
                        lines.push(String::new());
                    }
                    lines.extend([
                        format!(
                            "Connected to {} {} ({file}) in {}.",
                            server.name,
                            server.version,
                            editor.as_deref().unwrap_or("an editor")
                        ),
                        "Waiting for the cursor.".to_string(),
                        String::new(),
                    ]);
                    lines.extend(editor_advice(editor.as_deref()));
                    ("Awaiting the cursor".to_string(), lines)
                }
                // Unknown, or a mode of a newer protocol crate.
                _ => (
                    "Connected".to_string(),
                    vec![format!(
                        "Connected to {} {} ({file}); it produces snapshots in a way this oxilean-tui does not know (the server is newer).",
                        server.name, server.version
                    )],
                ),
            }
        }
    }
}

/// Draws the hint centred in `area`.
pub fn draw_hint(model: &Model, theme: &Theme, buf: &mut Buffer, area: Rect) {
    let (title, lines) = hint_lines(model);
    let width = area.width.saturating_sub(8).min(90);
    let inner_w = usize::from(width.saturating_sub(4)).max(1);
    let wrapped: Vec<String> = lines
        .iter()
        .flat_map(|l| text::wrap(l, inner_w, 0))
        .collect();
    let height = u16::try_from(wrapped.len() + 4).unwrap_or(u16::MAX);
    let r = centered(area, width, height);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme.style(Role::Accent))
        .title_top(TLine::from(format!(" {title} ")).style(theme.style(Role::Accent)));
    let inner = block.inner(r);
    block.render(r, buf);
    for (i, l) in wrapped.iter().enumerate() {
        let y = inner.y + 1 + u16::try_from(i).unwrap_or(0);
        if y >= inner.y + inner.height {
            break;
        }
        put_text(
            buf,
            theme,
            inner.x + 1,
            y,
            l,
            Role::Plain,
            inner.width.saturating_sub(2),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_infoview::protocol::ServerInfo;

    #[test]
    fn hints_follow_the_connection_state() {
        let mut m = Model::new(
            Source::Attach {
                endpoint: "the discovery directory".into(),
            },
            (100, 30),
        );
        assert_eq!(hint_lines(&m).0, "Searching");
        m.connection = Connection::Searching {
            attempt: 3,
            last_error: Some("connection refused".into()),
        };
        assert!(hint_lines(&m)
            .1
            .iter()
            .any(|l| l.contains("connection refused")));
        m.connection = Connection::Connected {
            server: ServerInfo::new("oxilean-lsp", "0.1.7"),
            mode: Mode::Lsp,
            file_uri: Some("file:///w/A.lean".into()),
            editor: Some("Visual Studio Code".into()),
        };
        let (title, lines) = hint_lines(&m);
        assert_eq!(title, "Awaiting the cursor");
        assert!(lines.iter().any(|l| l.contains("cursorMoved")));
        assert!(lines[0].contains("A.lean"));
    }

    #[test]
    fn advice_depends_on_the_editor() {
        assert!(editor_advice(Some("Neovim"))
            .join(" ")
            .contains("CursorMoved"));
        assert!(editor_advice(Some("helix")).join(" ").contains("space k"));
        assert!(editor_advice(None).join(" ").contains(".lean"));
    }
}
