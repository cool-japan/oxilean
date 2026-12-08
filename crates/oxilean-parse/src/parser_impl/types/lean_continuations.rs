//! A declaration that OxiLean's parser read to an end where Lean's grammar goes on.
//!
//! The term parser ends a term at the first token none of its forms continues with, and the
//! declaration ends with it. Lean does the same, and then elaborates the declaration and reports
//! an error at the next command: `theorem t (h : a = b) : b = a := h ¤ rfl` is elaborated as
//! `:= h` by Lean, which reports "Type mismatch" there and "expected token" at `¤` (real Lean
//! v4.37.0-rc1, `tui-r3-parse-work/p2/c01_lexchar.lean`). So a declaration that ends before a
//! token is no error in itself.
//!
//! It is one where Lean's grammar would continue: `h ▸ rfl` before OxiLean read `▸`,
//! `aux 1 where aux …` (a `where` clause OxiLean does not read), `x |>.succ`, `f $ x`. Lean
//! reads such a declaration whole; OxiLean has read a part of it, and whatever it would
//! elaborate from that part is not what the user wrote. [`Parser::lean_continues_after`] finds
//! these places from Lean's grammar: the first tokens of Lean's trailing term parsers, of its
//! leading term parsers that can be an application argument (with whitespace before them and in
//! a column past the command's, Lean's `argument`), and the parts of a declaration after its
//! body (`termination_by`, `decreasing_by`, `where`, `deriving`, …), listed in
//! `lean_continuations.tsv` (derived from the grammar dump of Lean in `oxilean-syntax`, pinned by
//! the tests). A declaration that ends there is a command that did not parse: the error stands
//! at the token, names it as one OxiLean's parser does not read there yet, and nothing of the
//! declaration is elaborated.
//!
//! A body that is a `by` block is read by Lean at `leadPrec` (`declBody`,
//! `Lean/Parser/Command.lean`): no term continues it, only the parts of the declaration do.

use super::*;
use crate::lexer::read::is_id_first;
use crate::tokens::Span;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The table of Lean's continuations (see the module documentation).
const LEAN_CONTINUATIONS: &str = include_str!("lean_continuations.tsv");

/// Lean's trailing term parsers that need the token to touch the term before it
/// (`checkNoWsBefore`): `proj` / `completion` (`.`), `explicitUniv` (`.{`), `namedPattern`
/// (`@`) in `Lean/Parser/Term.lean`, `getElem` (`noWs "["`) in `Init/GetElem.lean`.
const NO_WS_TRAILING: &[&str] = &[".", ".{", "@", "["];

/// How Lean continues a declaration with a token.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Roles {
    /// The first token of a trailing term parser.
    pub(super) trailing: bool,
    /// The first token of a leading term parser of precedence `argPrec` or more.
    pub(super) argument: bool,
    /// A part of the declaration after its body.
    pub(super) declaration: bool,
}

/// The rows of `lean_continuations.tsv`, by token.
pub(super) fn continuations() -> &'static HashMap<String, Roles> {
    static TABLE: OnceLock<HashMap<String, Roles>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = HashMap::new();
        for line in LEAN_CONTINUATIONS.lines() {
            if line.starts_with("# ") || line.trim().is_empty() {
                continue;
            }
            let mut cols = line.split('\t');
            let (Some(token), Some(roles)) = (cols.next(), cols.next()) else {
                continue;
            };
            let mut r = Roles::default();
            for role in roles.split(',') {
                match role {
                    "trailing" => r.trailing = true,
                    "argument" => r.argument = true,
                    "declaration" => r.declaration = true,
                    _ => {}
                }
            }
            table.insert(token.to_string(), r);
        }
        table
    })
}

impl Parser {
    /// The token Lean's tokenizer reads at the current token (Lean's `tokenFn`): the longest
    /// token of its table there, unless an identifier is at least as long (then `None`: an
    /// identifier, or a literal, is no token of the table). Without the source text, the text
    /// of the current token.
    pub(super) fn lean_token_here(&self) -> Option<String> {
        let tok = self.current();
        let Some(rest) = self.source_rest(&tok.span) else {
            return Some(self.token_text(tok));
        };
        let first = rest.chars().next()?;
        let longest = crate::tokens::lean_table::longest_lean_token(rest).map(|t| t.text.as_str());
        if is_id_first(first) || first == '\u{00AB}' {
            let ident_len = match &tok.kind {
                TokenKind::Error(_) => 0,
                // `s!"…"`: Lean's tokenizer reads the token `s!` (longer than the identifier `s`).
                TokenKind::InterpolatedString(_) => 1,
                _ => self.token_text(tok).len(),
            };
            return longest.filter(|t| t.len() >= ident_len).map(str::to_string);
        }
        if first.is_ascii_digit() || first == '"' || first == '\'' {
            return None;
        }
        longest.map(str::to_string)
    }

    /// The source text from the start of `span` to the end of the input.
    fn source_rest(&self, span: &Span) -> Option<&str> {
        let range = self.byte_range(&Span::new(span.start, span.start, span.line, span.column))?;
        self.source.as_deref()?.get(range.start..)
    }

    /// After a declaration that started at token `start` and was read up to the current
    /// token: the error when Lean's grammar continues the declaration with this token (see
    /// the module documentation), `None` when Lean ends it here too.
    pub(super) fn lean_continues_after(
        &self,
        start: usize,
        decl: &Located<Decl>,
    ) -> Option<ParseError> {
        if self.is_eof() || self.is_decl_start_at(self.pos) {
            return None;
        }
        if matches!(
            self.current().kind,
            TokenKind::End | TokenKind::DocComment(_)
        ) {
            return None;
        }
        let Some(text) = self.lean_token_here() else {
            return self.argument_continues(start, decl);
        };
        let roles = continuations().get(&text).copied()?;
        // `optDeriving` is `atomic("deriving " >> notSymbol "instance")`: `deriving instance` is
        // the next command.
        if text == "deriving" && self.peek().kind == TokenKind::Instance {
            return None;
        }
        let last_end = self.pos.checked_sub(1).map(|i| self.token_at(i).span.end)?;
        let ends_in_tactic_block = decl
            .value
            .tactic_blocks()
            .iter()
            .any(|b| b.span.start < last_end && last_end <= b.span.end);
        let ws_before = self.ws_before();
        let command_column = self.token_at(start).span.column;
        let trailing = roles.trailing && (!ws_before || !NO_WS_TRAILING.contains(&text.as_str()));
        let argument = roles.argument && ws_before && self.current().span.column > command_column;
        let continues = roles.declaration || (!ends_in_tactic_block && (trailing || argument));
        if !continues {
            return None;
        }
        let span = self.current().span.clone();
        let width = text
            .chars()
            .count()
            .max(span.end.saturating_sub(span.start));
        let at = Span::new(span.start, span.start + width, span.line, span.column);
        Some(continuation_error(&text, at))
    }

    /// The declaration's end before an identifier or a literal (no token of Lean's table): Lean's
    /// `argument` (`checkWsBefore >> checkColGt >> termParser argPrec`) reads it as an argument
    /// of the application the declaration ends with, when whitespace stands before it and it is
    /// in a column past the command's (Lean's saved position of the command; after the fields
    /// of an `instance … where`, past the first field's). OxiLean's term
    /// parser has stopped before it (a layout it does not read, such as a field with binders of
    /// an `instance … where`): the declaration is not read to its end.
    fn argument_continues(&self, start: usize, decl: &Located<Decl>) -> Option<ParseError> {
        let tok = self.current();
        let argument_start = matches!(
            tok.kind,
            TokenKind::Ident(_)
                | TokenKind::Nat(_)
                | TokenKind::Float(_)
                | TokenKind::String(_)
                | TokenKind::Char(_)
                | TokenKind::NameLit(_)
                | TokenKind::InterpolatedString(_)
        );
        if !argument_start || !self.ws_before() {
            return None;
        }
        if tok.span.column <= self.token_at(start).span.column {
            return None;
        }
        // After the fields of an `instance … where` the saved position is the first field's
        // column: a token at or left of it is no argument (it ends the fields and the command).
        if let (Decl::InstanceDecl { defs, .. }, Some(col)) = (&decl.value, self.where_fields_col) {
            if !defs.is_empty() && tok.span.column <= col {
                return None;
            }
        }
        let last_end = self.pos.checked_sub(1).map(|i| self.token_at(i).span.end)?;
        let ends_in_tactic_block = decl
            .value
            .tactic_blocks()
            .iter()
            .any(|b| b.span.start < last_end && last_end <= b.span.end);
        if ends_in_tactic_block {
            return None;
        }
        let text = self.token_text(tok);
        Some(continuation_error(&text, tok.span.clone()))
    }
}

/// The error of a declaration that ends where Lean's grammar goes on with `text` at `at`.
fn continuation_error(text: &str, at: Span) -> ParseError {
    crate::error_impl::other_error(
        format!(
            "OxiLean's parser does not read `{text}` here yet (Lean's grammar continues the \
             declaration with it): the declaration is not elaborated"
        ),
        at,
    )
}
