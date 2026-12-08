//! The editor's answers to `window/showDocument` (the side channel's `navigate`).
//!
//! - A `navigate` of an infoview client is checked first ([`navigable_uri`]): only a `file:` URI
//!   of a document open in the editor, or of an existing file inside one of the editor's
//!   workspace folders, after the path is normalised (percent-decoded, `.` and `..` resolved,
//!   symbolic links followed), is shown. Any other URI (another scheme such as `https:`,
//!   `command:` or `vscode:`, a file outside the workspace, a `..` path that leaves it) gets an
//!   `error` for the asking client and no request goes to the editor.
//! - An accepted `navigate` becomes a `window/showDocument` request with a fresh id (for the
//!   normalised URI); the id, the client and the file are kept while the answer is pending.
//! - An editor that did not declare `window.showDocument.support` in `initialize` gets no
//!   request: the client gets an `error` at once.
//! - The answer is matched by its id. `{"success": true}` ends it; `{"success": false}` or an
//!   error response becomes an `error` message to the client that asked, naming the file and
//!   the reason. A response with an id that is not pending (answered already, expired, or never
//!   sent) is ignored, with a line in the verbose log.
//! - At most [`MAX_PENDING`] requests are pending; the oldest goes when a new one would exceed
//!   that, and a request goes after [`PENDING_EXPIRY`]; in both cases the client is told that
//!   the editor did not answer.

use super::types::{editor_workspace_folders, path_to_file_uri, LspSession, RequestDispatcher};
use crate::lsp::{JsonRpcMessage, JsonValue, Position, Range};
use oxilean_infoview::protocol::ServerMessage;
use oxilean_infoview::transport::discovery::{comparable_path, containment_depth, uri_to_path};
use oxilean_infoview::transport::ClientId;
use std::collections::VecDeque;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

/// The most `window/showDocument` requests pending at once.
pub const MAX_PENDING: usize = 64;
/// How long an answer is waited for.
pub const PENDING_EXPIRY: Duration = Duration::from_secs(120);
/// The most lines the session's log keeps.
pub const LOG_LINES: usize = 256;

/// One pending request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingShow {
    /// The request id.
    pub id: u64,
    /// The infoview client that asked.
    pub client: ClientId,
    /// The file.
    pub uri: String,
    /// When it was sent.
    pub sent: Instant,
}

/// The pending `window/showDocument` requests, oldest first.
#[derive(Clone, Debug, Default)]
pub struct ShowDocuments {
    pending: VecDeque<PendingShow>,
}

impl ShowDocuments {
    /// How many are pending.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// Whether none is pending.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Adds a request; returns the requests dropped to stay within [`MAX_PENDING`] and those
    /// older than [`PENDING_EXPIRY`].
    pub fn add(&mut self, show: PendingShow) -> Vec<PendingShow> {
        let mut dropped = self.expire(show.sent);
        while self.pending.len() >= MAX_PENDING {
            if let Some(old) = self.pending.pop_front() {
                dropped.push(old);
            }
        }
        self.pending.push_back(show);
        dropped
    }

    /// Removes and returns the requests sent before `now - PENDING_EXPIRY`.
    pub fn expire(&mut self, now: Instant) -> Vec<PendingShow> {
        let mut dropped = Vec::new();
        while let Some(front) = self.pending.front() {
            if now.saturating_duration_since(front.sent) < PENDING_EXPIRY {
                break;
            }
            if let Some(old) = self.pending.pop_front() {
                dropped.push(old);
            }
        }
        dropped
    }

    /// Removes and returns the request with this id.
    pub fn take(&mut self, id: u64) -> Option<PendingShow> {
        let at = self.pending.iter().position(|p| p.id == id)?;
        self.pending.remove(at)
    }
}

/// The id of a response as the number this server sent (`None` for any other id).
fn id_number(id: &JsonValue) -> Option<u64> {
    match id {
        JsonValue::Number(n) if *n >= 0.0 && n.fract() == 0.0 && *n <= u64::MAX as f64 => {
            Some(*n as u64)
        }
        JsonValue::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// `path` with `.` and `..` resolved by its text (never above the root).
fn normalise_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Whether `navigate` may show `uri`, and the URI to show: a `file:` URI whose normalised path
/// is that of a document open in the editor (`open`: their URIs), or of an existing file inside
/// one of `folders` (the editor's workspace folders, file URIs). The error names why not.
pub fn navigable_uri(uri: &str, open: &[&String], folders: &[String]) -> Result<String, String> {
    if open.iter().any(|o| o.as_str() == uri) && uri.starts_with("file:") {
        return Ok(uri.to_string());
    }
    let Some(path) = uri_to_path(uri) else {
        return Err(
            "only file: URIs of open documents or of files in the workspace are shown".to_string(),
        );
    };
    let lexical = normalise_lexically(&path);
    let real = comparable_path(&lexical);
    let same_as_open = open
        .iter()
        .filter_map(|o| uri_to_path(o))
        .any(|p| comparable_path(&normalise_lexically(&p)) == real);
    if same_as_open {
        return Ok(path_to_file_uri(&real.to_string_lossy()));
    }
    if !real.is_file() {
        return Err("it is not an open document and no such file exists".to_string());
    }
    if folders
        .iter()
        .any(|f| containment_depth(f, &real).is_some())
    {
        return Ok(path_to_file_uri(&real.to_string_lossy()));
    }
    Err(if folders.is_empty() {
        "it is not an open document (the editor named no workspace folder)".to_string()
    } else {
        "it is neither an open document nor a file inside a workspace folder".to_string()
    })
}

/// The file of a URI as shown in a message (its last path segment).
fn file_label(uri: &str) -> String {
    uri.rsplit('/').next().unwrap_or(uri).to_string()
}

impl LspSession {
    /// Logs `line`: kept in [`LspSession::log_lines`] (the last [`LOG_LINES`]) and, with
    /// `--verbose`, written to stderr.
    pub fn log(&mut self, line: String) {
        if self.verbose {
            eprintln!("oxilean lsp: {line}");
        }
        if self.log_lines.len() >= LOG_LINES {
            self.log_lines.remove(0);
        }
        self.log_lines.push(line);
    }

    /// Tells the client of `show` that its file was not opened, and why.
    fn refuse_show(&mut self, client: ClientId, uri: &str, reason: &str) {
        let message = format!("the editor did not open {}: {reason}", file_label(uri));
        self.log(format!("showDocument {uri}: {reason}"));
        if let Some(side) = self.side_channel.as_ref() {
            side.hub().send_to(client, ServerMessage::Error { message });
        }
    }

    fn drop_unanswered(&mut self, dropped: Vec<PendingShow>, why: &str) {
        for old in dropped {
            self.refuse_show(old.client, &old.uri, why);
        }
    }
}

impl<'a> RequestDispatcher<'a> {
    /// A side-channel `navigate`: a `window/showDocument` request to the editor, or an `error`
    /// to the client when the editor cannot show documents.
    pub(super) fn request_show_document(&mut self, client: ClientId, uri: String, at: Position) {
        let checked = {
            let open = self.session.server.document_store.uris();
            let folders = editor_workspace_folders(&self.session.workspace_config);
            navigable_uri(&uri, &open, &folders)
        };
        let uri = match checked {
            Ok(u) => u,
            Err(why) => {
                let reason = format!("navigate refused: {why}");
                self.session.refuse_show(client, &uri, &reason);
                return;
            }
        };
        if !self.session.show_document_support {
            self.session.refuse_show(
                client,
                &uri,
                "the editor did not declare window/showDocument support in initialize",
            );
            return;
        }
        let params = JsonValue::Object(vec![
            ("uri".to_string(), JsonValue::String(uri.clone())),
            ("takeFocus".to_string(), JsonValue::Bool(true)),
            (
                "selection".to_string(),
                Range::new(at.clone(), at).to_json(),
            ),
        ]);
        let id = self.session.next_request_id();
        let Some(number) = id_number(&id) else {
            return;
        };
        let dropped = self.session.show_documents.add(PendingShow {
            id: number,
            client,
            uri,
            sent: Instant::now(),
        });
        self.session.drop_unanswered(
            dropped,
            "the editor did not answer window/showDocument in time",
        );
        self.session
            .notification_queue
            .push(JsonRpcMessage::request(id, "window/showDocument", params));
    }

    /// A response of the editor (a message with an id and no method).
    pub(super) fn handle_response(&mut self, msg: &JsonRpcMessage) {
        if self.session.faults.drop_show_document_response() {
            return;
        }
        let expired = self.session.show_documents.expire(Instant::now());
        self.session.drop_unanswered(
            expired,
            "the editor did not answer window/showDocument in time",
        );
        let Some(id) = msg.id.as_ref() else {
            return;
        };
        let Some(show) = id_number(id).and_then(|n| self.session.show_documents.take(n)) else {
            self.session
                .log(format!("response with an unknown id {id:?} ignored"));
            return;
        };
        if let Some(error) = &msg.error {
            let reason = format!(
                "the editor answered with error {}: {}",
                error.code, error.message
            );
            self.session.refuse_show(show.client, &show.uri, &reason);
            return;
        }
        let success = msg
            .result
            .as_ref()
            .and_then(|r| r.get("success"))
            .and_then(|v| v.as_bool());
        match success {
            Some(true) => self.session.log(format!("showDocument {} done", show.uri)),
            Some(false) => self.session.refuse_show(
                show.client,
                &show.uri,
                "the editor refused it (success: false)",
            ),
            None => self.session.refuse_show(
                show.client,
                &show.uri,
                "the editor's answer has no success field",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(id: u64, sent: Instant) -> PendingShow {
        PendingShow {
            id,
            client: 1,
            uri: format!("file:///f{id}.lean"),
            sent,
        }
    }

    #[test]
    fn pending_is_bounded_and_expires() {
        let now = Instant::now();
        let mut s = ShowDocuments::default();
        for i in 0..MAX_PENDING as u64 {
            assert!(s.add(show(i, now)).is_empty());
        }
        let dropped = s.add(show(1000, now));
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].id, 0);
        assert_eq!(s.len(), MAX_PENDING);
        assert!(s.take(1000).is_some());
        assert!(s.take(1000).is_none());
        let later = now + PENDING_EXPIRY;
        assert_eq!(s.expire(later).len(), MAX_PENDING - 1);
        assert!(s.is_empty());
    }

    #[test]
    fn ids_match_numbers_only() {
        assert_eq!(id_number(&JsonValue::Number(7.0)), Some(7));
        assert_eq!(id_number(&JsonValue::String("7".to_string())), Some(7));
        assert_eq!(id_number(&JsonValue::Number(7.5)), None);
        assert_eq!(id_number(&JsonValue::Null), None);
    }
}
