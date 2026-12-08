//! The infoview requests of the production dispatcher and the cursor source of the side
//! channel:
//!
//! - `oxilean/plainGoal` and `oxilean/tacticState` (see [`crate::lsp::infoview::goals`]);
//! - `oxilean/cursorMoved { textDocument: { uri }, position }` (a notification; editors
//!   with the bundled extension send it on every selection change; `uri` at the top level is
//!   accepted too);
//! - the positions of hover, documentHighlight, completion, codeAction (its range's start),
//!   plainGoal and tacticState requests, so editors without a plugin still drive the cursor;
//! - `textDocument/documentHighlight`: the occurrences of the identifier under the cursor;
//! - the side channel's client messages: `navigate` becomes a `window/showDocument` request to
//!   the editor (its answer: [`super::show_document`]), `set_cursor` moves the cursor.

use super::types::RequestDispatcher;
use crate::lsp::infoview::bridge::{info_position, param_position, text_document_uri};
use crate::lsp::infoview::goals;
use crate::lsp::{JsonValue, Position, Range};
use oxilean_infoview::protocol::{ClientMessage, CursorSource, Position as InfoPosition};
use oxilean_infoview::transport::Incoming;

/// The URI and position of a cursor-carrying message: `textDocument.uri` (or a top-level
/// `uri`) and `position` (or the start of `range`, as codeAction sends it).
pub(super) fn cursor_of(params: &JsonValue) -> Option<(String, Position)> {
    let uri = text_document_uri(params)
        .or_else(|| params.get("uri").and_then(|v| v.as_str()))?
        .to_string();
    let position = param_position(params).or_else(|| {
        params
            .get("range")
            .and_then(|r| Range::from_json(r).ok())
            .map(|r| r.start)
    })?;
    Some((uri, position))
}

impl<'a> RequestDispatcher<'a> {
    /// The protocol position of an LSP position in `uri` (UTF-16 columns; with the planted
    /// fault `code_point_columns`, code points).
    fn info_position_in(&self, uri: &str, position: &Position) -> InfoPosition {
        if !self.session.faults.code_point_columns() {
            return info_position(position);
        }
        let byte = self.session.server.elaboration(uri).and_then(|s| {
            let src = s.source();
            let line_start = src
                .split_inclusive('\n')
                .take(position.line as usize)
                .map(str::len)
                .sum::<usize>();
            let rest = src.get(line_start..)?;
            let offset = rest
                .char_indices()
                .nth(position.character as usize)
                .map_or(rest.len(), |(i, _)| i);
            Some(line_start + offset)
        });
        InfoPosition::new(position.line, position.character, byte)
    }

    /// The parameters of a term query (hover, definition, references, highlight) as the server
    /// reads them: unchanged, or, with the planted fault `code_point_columns`, with the position's
    /// `character` (UTF-16 code units) taken as a count of code points.
    pub(super) fn term_query_params(&mut self, params: &JsonValue) -> JsonValue {
        let Some((uri, position)) = cursor_of(params) else {
            return params.clone();
        };
        self.ensure_fresh(&uri);
        if !self.session.faults.code_point_columns() {
            return params.clone();
        }
        let Some(doc) = self.session.server.document_store.get_document(&uri) else {
            return params.clone();
        };
        let line = doc.get_line(position.line).unwrap_or_default();
        let units: usize = line
            .chars()
            .take(position.character as usize)
            .map(char::len_utf16)
            .sum();
        let moved = Position::new(position.line, units as u32);
        match params {
            JsonValue::Object(fields) => JsonValue::Object(
                fields
                    .iter()
                    .map(|(k, v)| match k.as_str() {
                        "position" => (k.clone(), moved.to_json()),
                        _ => (k.clone(), v.clone()),
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// A cursor position from the editor: elaborate the file if needed and tell the side
    /// channel (nothing when it does not run).
    pub(super) fn cursor_event(&mut self, uri: &str, position: Position, source: CursorSource) {
        if self.session.side_channel.is_none() {
            return;
        }
        self.ensure_fresh(uri);
        let session = &mut *self.session;
        if let Some(side) = session.side_channel.as_mut() {
            side.cursor_moved(uri, position, source, session.server.elaborations.get(uri));
        }
    }

    /// The cursor of an editor request (hover, completion, …).
    pub(super) fn request_cursor(&mut self, params: &JsonValue) {
        if let Some((uri, position)) = cursor_of(params) {
            self.cursor_event(&uri, position, CursorSource::EditorRequest);
        }
    }

    /// `oxilean/cursorMoved`.
    pub(super) fn handle_cursor_moved(&mut self, params: &JsonValue) {
        if let Some((uri, position)) = cursor_of(params) {
            self.cursor_event(&uri, position, CursorSource::Editor);
        }
    }

    /// `oxilean/plainGoal`: Lean's `$/lean/plainGoal` result at the position (`null` outside
    /// tactic steps or for a document that is not open).
    pub(super) fn handle_plain_goal(&mut self, params: &JsonValue) -> JsonValue {
        let Some((uri, position)) = cursor_of(params) else {
            return JsonValue::Null;
        };
        self.ensure_fresh(&uri);
        let at = self.info_position_in(&uri, &position);
        let first_only = self.session.faults.plain_goal_first_only();
        let drop_unknown = self.session.faults.plain_goal_drops_unknown_run();
        match self.session.server.elaboration(&uri) {
            Some(session) => {
                let mut snapshot = session.snapshot(at);
                if first_only {
                    truncate_shown_goals(&mut snapshot);
                }
                if drop_unknown {
                    drop_unknown_runs(&mut snapshot);
                }
                goals::plain_goal(&snapshot)
            }
            None => JsonValue::Null,
        }
    }

    /// `oxilean/tacticState`: the selected steps with goals before, after and their diff, or
    /// why the declaration has no trace (`null` for a document that is not open).
    pub(super) fn handle_tactic_state(&mut self, params: &JsonValue) -> JsonValue {
        let Some((uri, position)) = cursor_of(params) else {
            return JsonValue::Null;
        };
        self.ensure_fresh(&uri);
        let at = self.info_position_in(&uri, &position);
        match self.session.server.elaboration(&uri) {
            Some(session) => goals::tactic_state(&session.snapshot(at)),
            None => JsonValue::Null,
        }
    }

    /// `textDocument/documentHighlight`: every occurrence of the symbol under the cursor in the
    /// document, from the term information (a local by its binder, a constant by its name; its
    /// binder or declared name included; kind 1, text).
    pub(super) fn handle_document_highlight(&mut self, params: &JsonValue) -> JsonValue {
        let params = self.term_query_params(params);
        let Some((uri, position)) = cursor_of(&params) else {
            return JsonValue::Array(Vec::new());
        };
        // The symbol's occurrences in the document, its binder or declared name included.
        let highlights = self
            .session
            .server
            .references_at(&uri, &position, true)
            .into_iter()
            .map(|loc| {
                JsonValue::Object(vec![
                    ("range".to_string(), loc.range.to_json()),
                    ("kind".to_string(), JsonValue::Number(1.0)),
                ])
            })
            .collect();
        JsonValue::Array(highlights)
    }

    /// A message of a side-channel client.
    pub fn handle_infoview_message(&mut self, incoming: Incoming) {
        match incoming.message {
            ClientMessage::Navigate { .. } if self.session.faults.drop_navigate() => {}
            ClientMessage::Navigate { uri, position } => {
                let pos = Position::new(position.line, position.character);
                self.request_show_document(incoming.client, uri, pos);
            }
            ClientMessage::SetCursor { uri, position } => {
                let pos = Position::new(position.line, position.character);
                self.cursor_event(&uri, pos, CursorSource::Client);
            }
            // The hub answers `ready` itself.
            ClientMessage::Ready { .. } => {}
            // A message of a newer protocol crate: ignored.
            _ => {}
        }
    }
}

/// The planted fault `plain_goal_drops_unknown_run`: forgets the shown sides whose goals after
/// are not known, so the answer comes from the other runs.
fn drop_unknown_runs(snapshot: &mut oxilean_infoview::Snapshot) {
    use oxilean_infoview::protocol::{ProofState, Side};
    if let Some(block) = snapshot.block.as_mut() {
        if let ProofState::Traced { dag, current } = &mut block.proof {
            let unknown = |n: usize| dag.nodes.get(n).is_some_and(|node| node.after_not_run);
            let kept: Vec<_> = current
                .shown
                .iter()
                .filter(|s| !(s.side == Side::After && unknown(s.node)))
                .cloned()
                .collect();
            if !kept.is_empty() {
                current.shown = kept;
            }
        }
    }
}

/// The planted fault `plain_goal_first_only`: keeps the first shown goal only.
fn truncate_shown_goals(snapshot: &mut oxilean_infoview::Snapshot) {
    if let Some(block) = snapshot.block.as_mut() {
        if let oxilean_infoview::protocol::ProofState::Traced { current, .. } = &mut block.proof {
            current.goals.truncate(1);
        }
    }
}
