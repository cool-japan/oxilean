//! Document synchronisation of the production dispatcher: `didOpen`, `didChange` (incremental
//! and full changes, applied in order), `didSave`, `didClose`, and the re-elaboration that
//! follows them.
//!
//! A change only marks its document as pending. The server loop flushes the pending documents
//! when no further message is waiting (so a burst of keystrokes is elaborated once), and every
//! request that reads an elaboration flushes its own document first. A flush elaborates the
//! document through the frontend, publishes its diagnostics, and tells the infoview side
//! channel.

use super::types::RequestDispatcher;
use crate::lsp::analysis::analyze_document_incremental;
use crate::lsp::{JsonValue, Range};
use oxilean_parse::incremental::TextChange;

/// Planted faults of the dispatcher (for the gate tests only). They exist in test builds only:
/// in the program every fault check below is the constant `false` (GK-M12).
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerFaults {
    /// `didChange` applies the edit but does not re-elaborate the document.
    pub no_reelaborate_on_change: bool,
    /// The infoview requests and the term queries (hover, definition, references, highlight)
    /// read `character` as code points instead of UTF-16 code units.
    pub code_point_columns: bool,
    /// `oxilean/plainGoal` answers with the first goal only.
    pub plain_goal_first_only: bool,
    /// A side-channel `navigate` is dropped instead of becoming `window/showDocument`.
    pub drop_navigate: bool,
    /// The editor's responses (to `window/showDocument`) are dropped unread: a refusal never
    /// reaches the infoview client that asked.
    pub drop_show_document_response: bool,
    /// The published diagnostics again include the errors of the old token-level lexer pass
    /// (false `lexer error: unexpected character: ·` on every focus bullet).
    pub legacy_lexer_diagnostics: bool,
    /// The fault `l_other_file` of the verification: a re-elaboration of a file that is not in
    /// focus is broadcast on the side channel (its diagnostics, and its snapshot at the focused
    /// file's cursor) as if it were the focused file.
    pub l_other_file: bool,
    /// The hover over a tactic shows the goals after the first selected step instead of the
    /// goals `oxilean/plainGoal` answers at the cursor (the hover's rule before GK-m05).
    pub hover_goals_after: bool,
    /// `oxilean/plainGoal` drops the shown side of a run whose goals after are not known and
    /// answers from the other runs (a failed run beside one that closed its goal reads "no
    /// goals"; the rule before round 3's release fixer).
    pub plain_goal_drops_unknown_run: bool,
}

/// Planted faults of the dispatcher: none outside test builds.
#[cfg(not(test))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerFaults {}

/// One reader per fault: the field in test builds, `false` in the program.
macro_rules! fault_readers {
    ($($name:ident),* $(,)?) => {
        impl ServerFaults {
            $(
                #[doc = concat!("Whether the planted fault `", stringify!($name), "` is on.")]
                #[cfg(test)]
                pub(crate) fn $name(&self) -> bool {
                    self.$name
                }

                #[doc = concat!("The planted fault `", stringify!($name), "`: never on in the program.")]
                #[cfg(not(test))]
                pub(crate) fn $name(&self) -> bool {
                    false
                }
            )*
        }
    };
}

fault_readers!(
    no_reelaborate_on_change,
    code_point_columns,
    plain_goal_first_only,
    drop_navigate,
    drop_show_document_response,
    legacy_lexer_diagnostics,
    l_other_file,
    hover_goals_after,
    plain_goal_drops_unknown_run
);

fn uri_of(params: &JsonValue) -> Option<String> {
    params
        .get("textDocument")
        .and_then(|td| td.get("uri"))
        .and_then(|v| v.as_str())
        .map(String::from)
}

impl<'a> RequestDispatcher<'a> {
    /// `textDocument/didOpen`: store the document, record its imports, elaborate it soon.
    pub(super) fn handle_did_open(&mut self, params: &JsonValue) {
        if let Some(uri) = self.session.server.handle_text_document_did_open(params) {
            if let Some(doc) = self.session.server.document_store.get_document(&uri) {
                let content = doc.content.clone();
                self.session
                    .dependency_graph
                    .update_from_content(&uri, &content);
            }
            self.session.pending_elaboration.insert(uri);
        }
    }

    /// `textDocument/didChange`: apply every change in order (a change with a `range` is an
    /// incremental edit in UTF-16 positions, one without replaces the text), take the version
    /// of the message, and elaborate the document soon.
    pub(super) fn handle_did_change(&mut self, params: &JsonValue) {
        let Some(uri) = uri_of(params) else {
            return;
        };
        let version = params
            .get("textDocument")
            .and_then(|td| td.get("version"))
            .and_then(|v| v.as_i64());
        if let Some(changes) = params.get("contentChanges").and_then(|v| v.as_array()) {
            for change in changes {
                let Some(text) = change.get("text").and_then(|v| v.as_str()) else {
                    continue;
                };
                match change.get("range").map(Range::from_json) {
                    Some(Ok(range)) => self.apply_incremental_change(&uri, &range, text),
                    Some(Err(_)) => continue,
                    None => {
                        let current = self
                            .session
                            .server
                            .document_store
                            .get_document(&uri)
                            .map_or(0, |d| d.version);
                        self.session.server.document_store.update_document(
                            &uri,
                            version.unwrap_or(current),
                            text,
                        );
                        self.session.server.cache.invalidate(&uri);
                    }
                }
            }
        }
        if let (Some(v), Some(doc)) = (
            version,
            self.session.server.document_store.get_document_mut(&uri),
        ) {
            doc.version = v;
        }
        if let Some(doc) = self.session.server.document_store.get_document(&uri) {
            let content = doc.content.clone();
            self.session
                .dependency_graph
                .update_from_content(&uri, &content);
        }
        if !self.session.faults.no_reelaborate_on_change() {
            self.session.pending_elaboration.insert(uri);
        }
    }

    /// Apply one incremental change: the range (UTF-16 positions, 0-based lines) is converted
    /// to byte offsets (a position past the end of a line is the end of that line, a line past
    /// the end of the text is the end of the text), the new text spliced in, and the cached
    /// tokens re-lexed incrementally.
    fn apply_incremental_change(&mut self, uri: &str, range: &Range, new_text: &str) {
        let (new_content, text_change, version) = {
            let Some(doc) = self.session.server.document_store.get_document(uri) else {
                return;
            };
            let old_content = doc.content.as_str();
            let content_len = old_content.len();
            let start_byte = doc
                .position_to_offset(&range.start)
                .unwrap_or(content_len)
                .min(content_len);
            let end_byte = doc
                .position_to_offset(&range.end)
                .unwrap_or(content_len)
                .min(content_len)
                .max(start_byte);
            let start_char = old_content[..start_byte].chars().count();
            let end_char = old_content[..end_byte].chars().count();
            let mut nc = String::with_capacity(
                content_len.saturating_sub(end_byte - start_byte) + new_text.len(),
            );
            nc.push_str(&old_content[..start_byte]);
            nc.push_str(new_text);
            nc.push_str(&old_content[end_byte..]);
            (
                nc,
                TextChange::new(start_char, end_char, new_text),
                doc.version,
            )
        };
        let old_cached_tokens = self
            .session
            .server
            .document_store
            .get_document(uri)
            .map(|d| d.cached_tokens.clone())
            .unwrap_or_default();
        self.session
            .server
            .document_store
            .update_document(uri, version, new_content);
        if let Some(doc) = self.session.server.document_store.get_document_mut(uri) {
            doc.cached_tokens = old_cached_tokens;
            let env = &self.session.server.env;
            let _ = analyze_document_incremental(doc, &text_change, env);
        }
        self.session.server.cache.invalidate(uri);
    }

    /// `textDocument/didClose`: forget the document and its elaboration, publish an empty
    /// diagnostics list for it (the editor clears its markers), and tell the side channel.
    pub(super) fn handle_did_close(&mut self, params: &JsonValue) {
        if let Some(uri) = self.session.server.handle_text_document_did_close(params) {
            self.session.pending_elaboration.remove(&uri);
            self.session.dependency_graph.remove_file(&uri);
            self.session.publish_diagnostics(&uri, Vec::new(), None);
            if let Some(side) = self.session.side_channel.as_mut() {
                side.closed(&uri);
            }
        }
    }

    /// `textDocument/didSave`: with `checkOnSave` (the default), elaborate the document and the
    /// open documents that import it now. The text sent with the notification (when the
    /// client includes it) replaces a stale buffer.
    pub(super) fn handle_did_save(&mut self, params: &JsonValue) {
        let Some(uri) = uri_of(params) else {
            return;
        };
        if let Some(text) = params.get("text").and_then(|v| v.as_str()) {
            let stale = self
                .session
                .server
                .document_store
                .get_document(&uri)
                .is_some_and(|d| d.content != text);
            if stale {
                let version = self
                    .session
                    .server
                    .document_store
                    .get_document(&uri)
                    .map_or(0, |d| d.version);
                self.session
                    .server
                    .document_store
                    .update_document(&uri, version, text);
                self.session.pending_elaboration.insert(uri.clone());
            }
        }
        if !self.session.workspace_config.check_on_save {
            return;
        }
        self.session.pending_elaboration.insert(uri.clone());
        let mut targets = vec![uri.clone()];
        targets.extend(self.session.dependency_graph.get_dependents(&uri));
        for target in targets {
            if self
                .session
                .server
                .document_store
                .get_document(&target)
                .is_some()
            {
                self.session.pending_elaboration.insert(target.clone());
                self.ensure_fresh(&target);
            }
        }
    }

    /// Elaborate `uri` now if it is pending or its elaboration is not of its current text;
    /// then publish its diagnostics and tell the side channel. Does nothing for a document
    /// that is not open.
    pub fn ensure_fresh(&mut self, uri: &str) {
        let was_pending = self.session.pending_elaboration.remove(uri);
        let stale = self
            .session
            .server
            .document_store
            .get_document(uri)
            .is_some_and(|d| !self.session.server.elaborations.is_current(uri, &d.content));
        if !was_pending && !stale {
            return;
        }
        if self
            .session
            .server
            .document_store
            .get_document(uri)
            .is_none()
        {
            return;
        }
        let legacy = self.session.faults.legacy_lexer_diagnostics();
        let diagnostics = self.session.server.validate_document_with(uri, legacy);
        let version = self
            .session
            .server
            .document_store
            .get_document(uri)
            .map(|d| d.version);
        self.session.publish_diagnostics(uri, diagnostics, version);
        let session = &mut *self.session;
        if let (Some(side), Some(elab)) = (
            session.side_channel.as_mut(),
            session.server.elaborations.get(uri),
        ) {
            side.reelaborated_with(uri, elab, session.faults.l_other_file());
        }
    }

    /// Elaborate every pending document (see [`RequestDispatcher::ensure_fresh`]).
    pub fn flush_pending(&mut self) {
        let pending: Vec<String> = self.session.pending_elaboration.iter().cloned().collect();
        for uri in pending {
            self.ensure_fresh(&uri);
        }
    }
}
