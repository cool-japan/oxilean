//! LSP server core: LspConfig and LspServer implementation.

use crate::lsp::document::line_byte;
use std::collections::HashMap;

use oxilean_infoview::session::FileSession;
use oxilean_kernel::{Environment, Name};
use oxilean_parse::{LspPosition, PositionMap};

use super::analysis::{
    analyze_document, format_document, lsp_diagnostics, make_code_action, AnalysisCache,
};
use super::document::{name_start, Document, DocumentStore};
use super::infoview::Elaborations;
use super::json_rpc::JsonValue;
use super::lsp_types::{
    CompletionItem, Hover, InitializeResult, Location, MarkupContent, ParameterInformation,
    Position, Range, ServerCapabilities, SignatureHelp, SignatureInformation, SymbolKind,
    TextDocumentItem, TextEdit,
};
use super::{SERVER_NAME, SERVER_VERSION};

mod term_queries;

// ── Position ↔ byte-offset helpers ────────────────────────────────────────────

/// Convert an LSP `Position` (0-based line, UTF-16 column) to a byte offset in `content`,
/// through the position mapper ([`PositionMap`]).
///
/// Returns `None` if the line does not exist.
fn position_to_offset(content: &str, line: u32, character: u32) -> Option<usize> {
    let map = PositionMap::new(content);
    if line as usize >= map.line_count() {
        return None;
    }
    Some(map.lsp_to_byte(LspPosition::new(line, character)))
}

/// Whether `range` holds `pos` (an empty range holds its start).
fn range_holds(range: &Range, pos: &Position) -> bool {
    let key = |p: &Position| (p.line, p.character);
    if range.start == range.end {
        return key(pos) == key(&range.start);
    }
    key(&range.start) <= key(pos) && key(pos) < key(&range.end)
}

/// Keep at most `max` diagnostics (`max` is at least 1): when there are more, the first
/// `max - 1` stay and a last information item at the start of the first dropped one says how
/// many were left out.
fn cap_diagnostics(diagnostics: &mut Vec<super::lsp_types::Diagnostic>, max: usize) {
    let max = max.max(1);
    if diagnostics.len() <= max {
        return;
    }
    let keep = max - 1;
    let left_out = diagnostics.len() - keep;
    let at = diagnostics[keep].range.clone();
    diagnostics.truncate(keep);
    let mut note = super::lsp_types::Diagnostic::new(
        Range::new(at.start.clone(), at.start),
        super::lsp_types::DiagnosticSeverity::Information,
        format!(
            "{left_out} more diagnostic(s) of this file are not shown (oxilean.maxDiagnostics = {max})"
        ),
    );
    note.source = Some("oxilean".to_string());
    diagnostics.push(note);
}

/// The protocol type of a mapper position.
fn lsp_position(pos: LspPosition) -> Position {
    Position::new(pos.line, pos.character)
}

// ── LspConfig ─────────────────────────────────────────────────────────────────

/// The default of `oxilean.maxDiagnostics` (the one value: the VS Code extension's
/// `package.json` and `docs/FAQ.md` state the same number).
pub const DEFAULT_MAX_DIAGNOSTICS: usize = 100;

/// Configuration for the LSP server.
#[derive(Clone, Debug)]
pub struct LspConfig {
    /// Maximum number of diagnostics to report.
    pub max_diagnostics: usize,
    /// Whether to enable completions.
    pub enable_completions: bool,
    /// Whether to enable hover.
    pub enable_hover: bool,
    /// Whether to enable go-to-definition.
    pub enable_goto_definition: bool,
}

impl Default for LspConfig {
    fn default() -> Self {
        Self {
            max_diagnostics: DEFAULT_MAX_DIAGNOSTICS,
            enable_completions: true,
            enable_hover: true,
            enable_goto_definition: true,
        }
    }
}

// ── LspServer ─────────────────────────────────────────────────────────────────

/// The core LSP server: the open documents, their elaborations and the request handlers. The
/// production dispatcher ([`crate::lsp::server::RequestDispatcher`]) owns one through its
/// session and is the only message dispatcher.
pub struct LspServer {
    /// Open document storage.
    pub document_store: DocumentStore,
    /// Kernel environment (the token-level analysis's environment; elaboration happens in
    /// [`LspServer::elaborations`], in the frontend's prelude environment).
    pub env: Environment,
    /// Server configuration.
    pub config: LspConfig,
    /// Analysis cache.
    pub cache: AnalysisCache,
    /// Whether the server has been initialized.
    pub initialized: bool,
    /// Whether a shutdown was requested.
    pub shutdown_requested: bool,
    /// The elaboration of every open document (frontend, tactic traces, info trees).
    pub elaborations: Elaborations,
}

impl LspServer {
    /// Create a new LSP server.
    pub fn new() -> Self {
        Self::with_config(LspConfig::default())
    }

    /// Create a new LSP server with custom config.
    pub fn with_config(config: LspConfig) -> Self {
        Self {
            document_store: DocumentStore::new(),
            env: Environment::new(),
            config,
            cache: AnalysisCache::new(),
            initialized: false,
            shutdown_requested: false,
            elaborations: Elaborations::new(),
        }
    }

    /// The `initialize` result: capabilities and `serverInfo` (name and the one version).
    pub fn handle_initialize(&mut self, _params: &JsonValue) -> JsonValue {
        self.initialized = true;
        let result = InitializeResult {
            capabilities: ServerCapabilities::oxilean_defaults(),
            server_name: SERVER_NAME.to_string(),
            server_version: SERVER_VERSION.to_string(),
        };
        result.to_json()
    }

    /// Handle shutdown request.
    pub fn handle_shutdown(&mut self) -> JsonValue {
        self.shutdown_requested = true;
        JsonValue::Null
    }

    /// Handle textDocument/didOpen: stores the document. It is elaborated when the dispatcher
    /// flushes its pending elaborations, or on demand ([`LspServer::ensure_elaborated`]).
    /// Returns the URI.
    pub fn handle_text_document_did_open(&mut self, params: &JsonValue) -> Option<String> {
        let td = params.get("textDocument")?;
        let item = TextDocumentItem::from_json(td).ok()?;
        self.document_store
            .open_document(&item.uri, item.version, &item.text);
        self.cache.invalidate(&item.uri);
        Some(item.uri)
    }

    /// Handle textDocument/didClose: forgets the document and its elaboration.
    pub fn handle_text_document_did_close(&mut self, params: &JsonValue) -> Option<String> {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str())?;
        self.document_store.close_document(uri);
        self.cache.invalidate(uri);
        self.elaborations.remove(uri);
        Some(uri.to_string())
    }

    /// Elaborates the document `uri` unless its current text is the one elaborated last.
    /// Returns `Some(true)` when it elaborated, `Some(false)` when the elaboration was current,
    /// `None` when the document is not open.
    pub fn ensure_elaborated(&mut self, uri: &str) -> Option<bool> {
        let doc = self.document_store.get_document(uri)?;
        if self.elaborations.is_current(uri, &doc.content) {
            return Some(false);
        }
        let text = doc.content.clone();
        self.elaborations.elaborate(uri, &text);
        Some(true)
    }

    /// The last elaboration of `uri` (call [`LspServer::ensure_elaborated`] first for the
    /// current text).
    pub fn elaboration(&self, uri: &str) -> Option<&FileSession> {
        self.elaborations.get(uri)
    }

    /// Handle textDocument/completion.
    pub fn handle_completion(&self, params: &JsonValue) -> JsonValue {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str());
        let position = params
            .get("position")
            .and_then(|p| Position::from_json(p).ok());

        if let (Some(uri), Some(pos)) = (uri, position) {
            let items = self.get_completions_at(uri, &pos);
            JsonValue::Array(items.iter().map(|c| c.to_json()).collect())
        } else {
            JsonValue::Array(Vec::new())
        }
    }

    /// Handle textDocument/hover.
    pub fn handle_hover(&self, params: &JsonValue) -> JsonValue {
        self.handle_hover_with(params, false)
    }

    /// [`LspServer::handle_hover`]; `after_state_fault`: the gate's planted fault
    /// `hover_goals_after`.
    pub(crate) fn handle_hover_with(
        &self,
        params: &JsonValue,
        after_state_fault: bool,
    ) -> JsonValue {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str());
        let position = params
            .get("position")
            .and_then(|p| Position::from_json(p).ok());

        if let (Some(uri), Some(pos)) = (uri, position) {
            if let Some(hover) = self.get_hover_info_with(uri, &pos, after_state_fault) {
                return hover.to_json();
            }
        }
        JsonValue::Null
    }

    /// Handle textDocument/definition.
    pub fn handle_goto_definition(&self, params: &JsonValue) -> JsonValue {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str());
        let position = params
            .get("position")
            .and_then(|p| Position::from_json(p).ok());

        if let (Some(uri), Some(pos)) = (uri, position) {
            if let Some(location) = self.find_definition(uri, &pos) {
                return location.to_json();
            }
        }
        JsonValue::Null
    }

    /// Handle textDocument/documentSymbol.
    pub fn handle_document_symbol(&self, params: &JsonValue) -> JsonValue {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str());

        if let Some(uri) = uri {
            if let Some(doc) = self.document_store.get_document(uri) {
                let analysis = analyze_document(uri, &doc.content, &self.env);
                return JsonValue::Array(analysis.symbols.iter().map(|s| s.to_json()).collect());
            }
        }
        JsonValue::Array(Vec::new())
    }

    /// Handle textDocument/formatting.
    pub fn handle_formatting(&self, params: &JsonValue) -> JsonValue {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str());

        if let Some(uri) = uri {
            if let Some(doc) = self.document_store.get_document(uri) {
                let edits = format_document(&doc.content);
                return JsonValue::Array(edits.iter().map(|e| e.to_json()).collect());
            }
        }
        JsonValue::Array(Vec::new())
    }

    /// Handle textDocument/signatureHelp.
    pub fn handle_signature_help(&self, params: &JsonValue) -> JsonValue {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str());
        let position = params
            .get("position")
            .and_then(|p| Position::from_json(p).ok());

        if let (Some(uri), Some(pos)) = (uri, position) {
            if let Some(help) = self.get_signature_help(uri, &pos) {
                return help.to_json();
            }
        }
        JsonValue::Null
    }

    /// Handle textDocument/references: every reference to the symbol under the cursor (a
    /// local by its binder, a constant of the file by its name), from the term information of
    /// the info tree; its binder or declared name too when `context.includeDeclaration`.
    pub fn handle_references(&self, params: &JsonValue) -> JsonValue {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str());
        let position = params
            .get("position")
            .and_then(|p| Position::from_json(p).ok());
        let include_declaration = params
            .get("context")
            .and_then(|c| c.get("includeDeclaration"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        match (uri, position) {
            (Some(uri), Some(pos)) => JsonValue::Array(
                self.references_at(uri, &pos, include_declaration)
                    .iter()
                    .map(|l| l.to_json())
                    .collect(),
            ),
            _ => JsonValue::Array(Vec::new()),
        }
    }

    /// Handle textDocument/codeAction.
    pub fn handle_code_action(&self, params: &JsonValue) -> JsonValue {
        let uri = params
            .get("textDocument")
            .and_then(|td| td.get("uri"))
            .and_then(|v| v.as_str());

        if let Some(uri) = uri {
            if let Some(doc) = self.document_store.get_document(uri) {
                let actions = self.get_code_actions(uri, &doc.content, params);
                return JsonValue::Array(actions);
            }
        }
        JsonValue::Array(Vec::new())
    }

    /// The diagnostics of document `uri` (elaborating it first when its text changed): exactly
    /// the diagnostics of the frontend's [`oxilean_elab::frontend::FileElab`] (parse,
    /// elaboration, tactic, kernel errors; the warnings of admitted proofs) at their ranges. No
    /// second lexer pass adds anything: the old token-level lexer does not know characters the
    /// parser reads (`·`, `⟨`, subscripts), so its errors were false. When there are more than
    /// [`LspConfig::max_diagnostics`], the first `max - 1` are kept and the last item says how
    /// many were left out.
    pub fn validate_document(&mut self, uri: &str) -> Vec<super::lsp_types::Diagnostic> {
        self.validate_document_with(uri, false)
    }

    /// [`LspServer::validate_document`]; with `legacy_lexer_pass` (a planted fault of the gate
    /// tests) the errors of the old lexer pass are added as before step GK-B12.
    pub(crate) fn validate_document_with(
        &mut self,
        uri: &str,
        legacy_lexer_pass: bool,
    ) -> Vec<super::lsp_types::Diagnostic> {
        if self.ensure_elaborated(uri).is_none() {
            return Vec::new();
        }
        let mut diagnostics = self
            .elaborations
            .get(uri)
            .map(|s| lsp_diagnostics(s.file()))
            .unwrap_or_default();
        if legacy_lexer_pass {
            if let Some(doc) = self.document_store.get_document(uri) {
                let lexical = analyze_document(uri, &doc.content, &self.env).diagnostics;
                for d in lexical {
                    let covered = diagnostics
                        .iter()
                        .any(|f| range_holds(&f.range, &d.range.start));
                    if !covered {
                        diagnostics.push(d);
                    }
                }
            }
        }
        cap_diagnostics(&mut diagnostics, self.config.max_diagnostics);
        diagnostics
    }

    /// Get completions at a position.
    pub fn get_completions_at(&self, uri: &str, pos: &Position) -> Vec<CompletionItem> {
        let mut items = Vec::new();

        // Get the document and try to determine context
        let prefix = if let Some(doc) = self.document_store.get_document(uri) {
            if let Some(line) = doc.get_line(pos.line) {
                let col = line_byte(line, pos.character);
                // Walk backwards to find the prefix
                let start = name_start(line, col);
                line[start..col].to_string()
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        // Add keyword completions
        let keywords = [
            "def",
            "theorem",
            "lemma",
            "axiom",
            "inductive",
            "structure",
            "class",
            "instance",
            "namespace",
            "section",
            "end",
            "variable",
            "open",
            "import",
            "export",
            "where",
            "let",
            "in",
            "fun",
            "forall",
            "match",
            "with",
            "if",
            "then",
            "else",
            "do",
            "have",
            "show",
            "by",
            "Prop",
            "Type",
            "Sort",
        ];
        for kw in &keywords {
            if prefix.is_empty() || kw.starts_with(&prefix) {
                items.push(CompletionItem::keyword(kw));
            }
        }

        // Add environment completions
        for name in self.env.constant_names() {
            let name_str = name.to_string();
            if prefix.is_empty() || name_str.starts_with(&prefix) {
                let detail = if self.env.is_inductive(name) {
                    "inductive type"
                } else if self.env.is_constructor(name) {
                    "constructor"
                } else {
                    "declaration"
                };
                items.push(CompletionItem::function(&name_str, detail));
            }
        }

        // Add snippet completions
        if prefix.is_empty() || "def".starts_with(&prefix) {
            items.push(CompletionItem::snippet(
                "def ...",
                "def ${1:name} : ${2:Type} := ${0:sorry}",
                "definition template",
            ));
        }
        if prefix.is_empty() || "theorem".starts_with(&prefix) {
            items.push(CompletionItem::snippet(
                "theorem ...",
                "theorem ${1:name} : ${2:Prop} := by\n  ${0:sorry}",
                "theorem template",
            ));
        }
        if prefix.is_empty() || "inductive".starts_with(&prefix) {
            items.push(CompletionItem::snippet(
                "inductive ...",
                "inductive ${1:Name} where\n  | ${0:ctor}",
                "inductive type template",
            ));
        }

        items
    }

    /// Get signature help at a position.
    fn get_signature_help(&self, uri: &str, pos: &Position) -> Option<SignatureHelp> {
        let doc = self.document_store.get_document(uri)?;
        let line = doc.get_line(pos.line)?;
        let col = line_byte(line, pos.character);

        // Walk backwards to find function name before '('
        let before = &line[..col];
        let paren_pos = before.rfind('(')?;
        let name_end = paren_pos;
        let name_start = name_start(before, name_end);
        if name_start == name_end {
            return None;
        }
        let func_name = &before[name_start..name_end];

        // Count commas to determine active parameter
        let after_paren = &before[paren_pos + 1..];
        let active_param = after_paren.chars().filter(|c| *c == ',').count() as u32;

        // Look up in environment
        let name = Name::str(func_name);
        if self.env.find(&name).is_some() {
            return Some(SignatureHelp {
                signatures: vec![SignatureInformation {
                    label: format!("{} (...)", func_name),
                    documentation: None,
                    parameters: vec![ParameterInformation {
                        label: "arg".to_string(),
                        documentation: None,
                    }],
                }],
                active_signature: 0,
                active_parameter: active_param,
            });
        }

        // Return a placeholder if the function is locally defined
        let analysis = analyze_document(uri, &doc.content, &self.env);
        for def in &analysis.definitions {
            if def.name == func_name {
                return Some(SignatureHelp {
                    signatures: vec![SignatureInformation {
                        label: format!("{} (...)", func_name),
                        documentation: None,
                        parameters: vec![],
                    }],
                    active_signature: 0,
                    active_parameter: active_param,
                });
            }
        }

        None
    }

    /// Get code actions for a context.
    fn get_code_actions(&self, uri: &str, content: &str, params: &JsonValue) -> Vec<JsonValue> {
        let mut actions = Vec::new();
        let diagnostics = params
            .get("context")
            .and_then(|c| c.get("diagnostics"))
            .and_then(|d| d.as_array());

        if let Some(diags) = diagnostics {
            for diag in diags {
                if let Some(msg) = diag.get("message").and_then(|m| m.as_str()) {
                    // Offer quick fixes based on diagnostic messages
                    if msg.contains("shadows existing declaration") {
                        actions.push(make_code_action(
                            "Rename to avoid shadowing",
                            uri,
                            Vec::new(),
                        ));
                    }
                }
            }
        }

        // Run lint engine and surface any auto-fix suggestions that intersect the range
        if let Some(doc) = self.document_store.get_document(uri) {
            if let Some(range_val) = params.get("range") {
                if let Ok(range) = Range::from_json(range_val) {
                    let lint_actions =
                        crate::lsp::code_actions::functions::lint_code_actions_for_range(
                            uri, content, doc, &range,
                        );
                    for action in lint_actions {
                        actions.push(action.to_json());
                    }
                }
            }
        }

        let _ = content; // suppress potential unused warning
        actions
    }
}

impl Default for LspServer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod cap_tests {
    use super::super::lsp_types::{Diagnostic, DiagnosticSeverity};
    use super::*;

    fn diags(n: u32) -> Vec<Diagnostic> {
        (0..n)
            .map(|i| {
                Diagnostic::new(
                    Range::new(Position::new(i, 2), Position::new(i, 5)),
                    DiagnosticSeverity::Error,
                    format!("d{i}"),
                )
            })
            .collect()
    }

    #[test]
    fn at_or_below_the_cap_nothing_changes() {
        for n in [0, 1, 99, 100] {
            let mut d = diags(n);
            cap_diagnostics(&mut d, 100);
            assert_eq!(d.len() as u32, n);
            assert!(d.iter().all(|x| x.message.starts_with('d')));
        }
    }

    #[test]
    fn above_the_cap_the_first_max_minus_one_stay_and_a_note_names_the_rest() {
        let mut d = diags(250);
        cap_diagnostics(&mut d, 100);
        assert_eq!(d.len(), 100);
        let kept: Vec<&str> = d[..99].iter().map(|x| x.message.as_str()).collect();
        let want: Vec<String> = (0..99).map(|i| format!("d{i}")).collect();
        assert_eq!(kept, want.iter().map(String::as_str).collect::<Vec<_>>());
        let note = &d[99];
        assert_eq!(
            note.message,
            "151 more diagnostic(s) of this file are not shown (oxilean.maxDiagnostics = 100)"
        );
        assert_eq!(note.severity, DiagnosticSeverity::Information);
        assert_eq!(note.source.as_deref(), Some("oxilean"));
        // At the start of the first diagnostic left out, empty.
        assert_eq!(
            note.range,
            Range::new(Position::new(99, 2), Position::new(99, 2))
        );
    }

    #[test]
    fn a_cap_of_zero_counts_as_one() {
        let mut d = diags(3);
        cap_diagnostics(&mut d, 0);
        assert_eq!(d.len(), 1);
        assert_eq!(
            d[0].message,
            "3 more diagnostic(s) of this file are not shown (oxilean.maxDiagnostics = 1)"
        );
        let mut d = diags(2);
        cap_diagnostics(&mut d, 1);
        assert_eq!(d.len(), 1);
        assert!(d[0].message.starts_with("2 more"));
    }
}
