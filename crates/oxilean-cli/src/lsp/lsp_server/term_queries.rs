//! Hover, go-to-definition and references of the LSP server, answered from the term
//! information of the document's info tree (`oxilean_elab::info_tree::term_queries`): a local
//! is identified by its binder, a constant by its name, so two locals of the same spelling (or a
//! local shadowing another) are told apart. Nothing here guesses from the word under the cursor.

use oxilean_elab::info_tree::{self, HoverInfo, InfoTree};
use oxilean_parse::{Lexer, PositionMap, TokenKind};

use super::{lsp_position, position_to_offset, LspServer};
use crate::lsp::analysis::get_keyword_hover;
use crate::lsp::lsp_types::{Hover, Location, MarkupContent, Position, Range};

/// The LSP range of the byte range `range` of `source`.
fn lsp_range(map: &PositionMap, range: (usize, usize)) -> Range {
    Range {
        start: lsp_position(map.byte_to_lsp(range.0)),
        end: lsp_position(map.byte_to_lsp(range.1)),
    }
}

/// The hover text of term information: the term (or the name under the cursor) with its type,
/// the expected type when it differs, and why a term was not elaborated.
pub(crate) fn term_hover_markdown(hover: &HoverInfo) -> Option<String> {
    let mut md = String::new();
    let subject = hover
        .name
        .as_ref()
        .map(|n| n.to_string())
        .or_else(|| hover.expr_text.clone());
    match (&subject, &hover.type_text) {
        (Some(subject), Some(ty)) => md.push_str(&format!("```lean\n{subject} : {ty}\n```\n")),
        (None, Some(ty)) => md.push_str(&format!("```lean\n{ty}\n```\n")),
        (Some(subject), None) if hover.not_elaborated.is_none() => {
            md.push_str(&format!("```lean\n{subject}\n```\n"))
        }
        _ => {}
    }
    if let Some(expected) = &hover.expected_text {
        if hover.type_text.as_deref() != Some(expected.as_str()) {
            md.push_str(&format!("\nexpected type: `{expected}`\n"));
        }
    }
    if let Some(cause) = &hover.not_elaborated {
        md.push_str(&format!("\nnot elaborated: {cause}\n"));
    }
    if let Some(doc) = &hover.doc {
        md.push('\n');
        md.push_str(doc);
        md.push('\n');
    }
    (!md.is_empty()).then_some(md)
}

/// The token of `source` (a keyword, when [`get_keyword_hover`] knows it) holding the byte offset `byte`, with its byte range.
fn keyword_at(source: &str, map: &PositionMap, byte: usize) -> Option<(String, (usize, usize))> {
    let tokens = Lexer::new(source).tokenize();
    let token = tokens.iter().find(|t| {
        let start = map.char_to_byte(t.span.start);
        let end = map.char_to_byte(t.span.end);
        start <= byte && byte < end
    })?;
    if matches!(
        token.kind,
        TokenKind::Eof | TokenKind::Error(_) | TokenKind::DocComment(_)
    ) {
        return None;
    }
    let range = (
        map.char_to_byte(token.span.start),
        map.char_to_byte(token.span.end),
    );
    Some((source.get(range.0..range.1)?.to_string(), range))
}

impl LspServer {
    /// The info trees of `uri` and its text, when the elaboration is of the current text.
    fn current_trees(&self, uri: &str) -> Option<(&[InfoTree], &str)> {
        let doc = self.document_store.get_document(uri)?;
        let session = self.elaborations.get(uri)?;
        (session.source() == doc.content)
            .then(|| (session.file().info_trees.as_slice(), doc.content.as_str()))
    }

    /// Hover at a position: the innermost term, binder or reference under the cursor (its type,
    /// from the term information) when it lies inside the selected tactic step (or no step is
    /// selected); otherwise the selected step with the goals shown there, from the same function
    /// as `oxilean/plainGoal` ([`crate::lsp::infoview::goals::tactic_hover`]); otherwise the help
    /// of the keyword under the cursor.
    pub fn get_hover_info_at(&self, uri: &str, pos: &Position) -> Option<Hover> {
        self.get_hover_info_with(uri, pos, false)
    }

    /// [`LspServer::get_hover_info_at`]; `after_state_fault` is the gate's planted fault
    /// `hover_goals_after` (see [`crate::lsp::infoview::goals::tactic_hover`]).
    pub(crate) fn get_hover_info_with(
        &self,
        uri: &str,
        pos: &Position,
        after_state_fault: bool,
    ) -> Option<Hover> {
        let source = self.document_store.get_document(uri)?.content.as_str();
        let byte = position_to_offset(source, pos.line, pos.character)?;
        let map = PositionMap::new(source);
        // A stale elaboration (of another text) answers nothing; the keyword help still does.
        let trees = self.current_trees(uri).map(|(t, _)| t).unwrap_or(&[]);
        let tactic = self
            .elaborations
            .get(uri)
            .filter(|s| s.source() == source)
            .and_then(|s| {
                let snapshot = s.snapshot(crate::lsp::infoview::bridge::info_position(pos));
                crate::lsp::infoview::goals::tactic_hover(&snapshot, after_state_fault)
            });
        let term = info_tree::hover_info_in(trees, byte).and_then(|h| {
            let md = term_hover_markdown(&h)?;
            Some((h.range, md))
        });
        let term_inside_tactic = match (&term, &tactic) {
            (Some((range, _)), Some((t, _))) => t.0 <= range.0 && range.1 <= t.1 && range != t,
            (Some(_), None) => true,
            _ => false,
        };
        if term_inside_tactic {
            if let Some((range, md)) = term {
                return Some(Hover::new(
                    MarkupContent::markdown(md),
                    Some(lsp_range(&map, range)),
                ));
            }
        }
        if let Some((range, md)) = tactic {
            return Some(Hover::new(
                MarkupContent::markdown(md),
                Some(lsp_range(&map, range)),
            ));
        }
        let (word, range) = keyword_at(source, &map, byte)?;
        let md = get_keyword_hover(&word)?;
        Some(Hover::new(
            MarkupContent::markdown(md),
            Some(lsp_range(&map, range)),
        ))
    }

    /// The definition of the symbol under the cursor: the binder of a local, the declared name of
    /// a constant of this file. `None` for a constant declared elsewhere (the prelude has no
    /// source) and where no symbol is.
    pub fn find_definition(&self, uri: &str, pos: &Position) -> Option<Location> {
        let (trees, source) = self.current_trees(uri)?;
        let byte = position_to_offset(source, pos.line, pos.character)?;
        let site = info_tree::find_definition(trees, byte)?;
        let def = site.def?;
        Some(Location::new(
            uri,
            lsp_range(&PositionMap::new(source), def),
        ))
    }

    /// The references to the symbol under the cursor (see [`info_tree::references_at`]), sorted.
    pub fn references_at(
        &self,
        uri: &str,
        pos: &Position,
        include_declaration: bool,
    ) -> Vec<Location> {
        let Some((trees, source)) = self.current_trees(uri) else {
            return Vec::new();
        };
        let Some(byte) = position_to_offset(source, pos.line, pos.character) else {
            return Vec::new();
        };
        let map = PositionMap::new(source);
        info_tree::references_at(trees, byte, include_declaration)
            .into_iter()
            .map(|r| Location::new(uri, lsp_range(&map, r)))
            .collect()
    }
}
