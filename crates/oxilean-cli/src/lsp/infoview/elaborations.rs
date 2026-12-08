//! The elaboration of every open document: one infoview [`FileSession`] per URI, elaborated
//! through the frontend (`oxilean_elab::frontend::elaborate_source`, prelude environment with
//! the std helpers, tactic tracing, info tree and term information on).

use oxilean_infoview::session::{FileSession, SessionOptions};
use std::collections::HashMap;

/// The open documents' elaborations.
pub struct Elaborations {
    sessions: HashMap<String, FileSession>,
    options: SessionOptions,
}

impl Default for Elaborations {
    fn default() -> Self {
        Self::new()
    }
}

impl Elaborations {
    /// No elaborations yet; the frontend's default options (continue after errors, trace
    /// tactics, info tree, timing) with term information recorded (`FrontendOptions::term_info`:
    /// hover, go-to-definition and references answer from it).
    pub fn new() -> Self {
        let mut options = SessionOptions::default();
        options.frontend.term_info = true;
        Self {
            sessions: HashMap::new(),
            options,
        }
    }

    /// Elaborates `text` as the content of `uri` (at once; nothing happens when the text is the
    /// one elaborated last). Returns the elaboration's generation (from 1, per document).
    pub fn elaborate(&mut self, uri: &str, text: &str) -> u64 {
        match self.sessions.get_mut(uri) {
            Some(session) => session.set_source(text),
            None => {
                let session = FileSession::from_source(uri, text, self.options.clone());
                let generation = session.generation();
                self.sessions.insert(uri.to_string(), session);
                generation
            }
        }
    }

    /// The last elaboration of `uri`.
    pub fn get(&self, uri: &str) -> Option<&FileSession> {
        self.sessions.get(uri)
    }

    /// Whether `uri` was elaborated with exactly `text`.
    pub fn is_current(&self, uri: &str, text: &str) -> bool {
        self.sessions.get(uri).is_some_and(|s| s.source() == text)
    }

    /// Forgets `uri` (the document was closed).
    pub fn remove(&mut self, uri: &str) -> bool {
        self.sessions.remove(uri).is_some()
    }

    /// The number of elaborated documents.
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// Whether no document is elaborated.
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elaborating_again_counts_generations_and_skips_equal_text() {
        let mut e = Elaborations::new();
        let a = "theorem t (p : Prop) (hp : p) : p := hp\n";
        assert_eq!(e.elaborate("file:///a.lean", a), 1);
        assert!(e.is_current("file:///a.lean", a));
        assert_eq!(e.elaborate("file:///a.lean", a), 1);
        assert_eq!(
            e.elaborate("file:///a.lean", "theorem u : True := True.intro\n"),
            2
        );
        assert!(!e.is_current("file:///a.lean", a));
        assert!(e.remove("file:///a.lean"));
        assert!(e.is_empty());
    }
}
