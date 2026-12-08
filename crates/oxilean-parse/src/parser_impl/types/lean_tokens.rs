//! The token Lean reads where a command cannot start.
//!
//! The present lexer splits symbols that are single tokens in Lean (`<|>`, `<|`, `|>.`, …: the
//! core operators it does not read yet). Lean's token function reads the longest token of its
//! table at the position (`tokenFn`, `matchPrefix` of the token trie), and its error at a
//! position where no command starts is at that token: `<|>` at the start of a line after a
//! tactic gives "unexpected token '<|>'; expected command" over the three characters. The
//! table is the term-level token table of Lean v4.37.0-rc1 that `notation_system` keeps beside
//! its tests (`lean_term_tokens.tsv`, compared with real Lean there).

use super::Parser;
use crate::error_impl::ParseError;
use crate::tokens::{Span, Token, TokenKind};
use std::sync::OnceLock;

/// The term-level token table of Lean (`lean_term_tokens.tsv`, first column; rows marked
/// `extra` are OxiLean tokens Lean does not have).
const LEAN_TERM_TOKENS: &str = include_str!("../../notation_system/lean_term_tokens.tsv");

/// Lean's symbol tokens (the tokens that do not start like an identifier).
fn lean_symbols() -> &'static [String] {
    static SYMBOLS: OnceLock<Vec<String>> = OnceLock::new();
    SYMBOLS.get_or_init(|| {
        LEAN_TERM_TOKENS
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut cols = l.split('\t');
                let token = cols.next()?;
                let status = cols.nth(1).unwrap_or_default();
                (!status.starts_with("extra")).then(|| token.to_string())
            })
            .filter(|t| t.chars().next().is_some_and(|c| !starts_identifier(c)))
            .collect()
    })
}

/// Whether `c` starts an identifier or a number (not a symbol token).
fn starts_identifier(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '«'
}

impl Parser {
    /// The error at a token where no command starts: at the longest token of Lean's table
    /// that the source has there, when that is longer than the current token (see the module
    /// documentation); at the current token otherwise.
    pub(super) fn unexpected_command_token(&self, start: Span) -> ParseError {
        let current = self.current().kind.clone();
        let Some(text) = self.lean_symbol_at(&start) else {
            return ParseError::unexpected(vec!["declaration".to_string()], current, start);
        };
        let width = text.chars().count();
        if width <= start.end.saturating_sub(start.start) {
            return ParseError::unexpected(vec!["declaration".to_string()], current, start);
        }
        let span = Span::new(start.start, start.start + width, start.line, start.column);
        ParseError::unexpected(
            vec!["declaration".to_string()],
            TokenKind::Symbol(text),
            span,
        )
    }

    /// An error inside a declaration that stands at a token of Lean's table OxiLean's parser
    /// does not read (`$`, `<|`, `|>.`, `‹`, …; see `tokens::lean_table`), where the lexer has
    /// an error or a shorter token: the error names Lean's token and covers it, instead of
    /// what the parser expected there ("expected expression, but got <").
    pub(super) fn name_unread_token(&self, err: ParseError) -> ParseError {
        let Some(index) = self
            .tokens
            .iter()
            .position(|t| t.span.start == err.span.start)
        else {
            return err;
        };
        // The lexer may have split Lean's token and the parser consumed its first pieces
        // (`<|` read as `<` then `|`): start at the earliest token that touches the error's one.
        let mut first = index;
        while first > 0
            && index - first < 3
            && self.tokens[first - 1].span.end == self.tokens[first].span.start
        {
            first -= 1;
        }
        for i in first..index {
            if let Some(e) = self.unread_token_from(i, index) {
                return e;
            }
        }
        let tok = &self.tokens[index];
        // `s!"…"` is Lean's token `s!` and a string: OxiLean's lexer has the whole literal as one
        // token, which no term of its parser reads.
        if matches!(tok.kind, TokenKind::InterpolatedString(_)) {
            let span = Span::new(
                tok.span.start,
                tok.span.start + 2,
                tok.span.line,
                tok.span.column,
            );
            return crate::error_impl::other_error(
                crate::tokens::lean_table::unread_token_message("s!"),
                span,
            );
        }
        if let TokenKind::Error(msg) = &tok.kind {
            if crate::tokens::lean_table::unread_token_in(msg).is_some() {
                return crate::error_impl::other_error(msg.clone(), tok.span.clone());
            }
            return err;
        }
        let Some(source) = self.source.as_deref() else {
            return err;
        };
        let at = Span::new(
            tok.span.start,
            tok.span.start,
            tok.span.line,
            tok.span.column,
        );
        let Some(rest) = self.byte_range(&at).and_then(|r| source.get(r.start..)) else {
            return err;
        };
        let Some(row) = crate::tokens::lean_table::longest_lean_token(rest) else {
            return err;
        };
        let width = row.text.chars().count();
        if row.is_read() || width <= tok.span.end.saturating_sub(tok.span.start) {
            return err;
        }
        let span = Span::new(
            tok.span.start,
            tok.span.start + width,
            tok.span.line,
            tok.span.column,
        );
        crate::error_impl::other_error(
            crate::tokens::lean_table::unread_token_message(&row.text),
            span,
        )
    }

    /// The error naming the unread token of Lean's table that starts at token `i` and reaches
    /// past the start of token `index`, if there is one.
    fn unread_token_from(&self, i: usize, index: usize) -> Option<ParseError> {
        let tok = &self.tokens[i];
        let at = Span::new(
            tok.span.start,
            tok.span.start,
            tok.span.line,
            tok.span.column,
        );
        let rest = self
            .byte_range(&at)
            .and_then(|r| self.source.as_deref()?.get(r.start..))?;
        let row = crate::tokens::lean_table::longest_lean_token(rest)?;
        let width = row.text.chars().count();
        if row.is_read() || tok.span.start + width <= self.tokens[index].span.start {
            return None;
        }
        let span = Span::new(
            tok.span.start,
            tok.span.start + width,
            tok.span.line,
            tok.span.column,
        );
        Some(crate::error_impl::other_error(
            crate::tokens::lean_table::unread_token_message(&row.text),
            span,
        ))
    }

    /// The token of Lean's table at the current token when OxiLean's parser does not read it
    /// (`<|` where the lexer has `<` and `|`): where a term the parser read stops before such a
    /// token, Lean's term goes on (a tactic's term `id <| hp` is not `id`).
    pub fn unread_token_here(&self) -> Option<String> {
        let tok = self.current();
        let at = Span::new(
            tok.span.start,
            tok.span.start,
            tok.span.line,
            tok.span.column,
        );
        let rest = self
            .byte_range(&at)
            .and_then(|r| self.source.as_deref()?.get(r.start..))?;
        let row = crate::tokens::lean_table::longest_lean_token(rest)?;
        (!row.is_read()).then(|| row.text.clone())
    }

    /// The longest symbol token of Lean's table that the source has at the start of `at`.
    fn lean_symbol_at(&self, at: &Span) -> Option<String> {
        let source = self.source.as_deref()?;
        let range = self.byte_range(&Span::new(at.start, at.start, at.line, at.column))?;
        let rest = source.get(range.start..)?;
        lean_symbols()
            .iter()
            .filter(|t| rest.starts_with(t.as_str()))
            .max_by_key(|t| t.len())
            .cloned()
    }
}

impl Parser {
    /// An error at the lexer's error of a literal (an unterminated string, a bad escape, …;
    /// `crate::lexer::read::LITERAL_ERRORS`) is Lean's error of that literal: its text, at its
    /// place (the lexer's empty token stands where Lean puts it), not what the parser expected
    /// there ("expected expression, but got <error: …>" blamed a token that is not there).
    pub(super) fn literal_error(err: ParseError) -> ParseError {
        match &err.kind {
            crate::error_impl::ParseErrorKind::UnexpectedToken {
                got: TokenKind::Error(msg),
                ..
            } if crate::lexer::read::is_literal_error_message(msg) => {
                crate::error_impl::other_error(msg.clone(), err.span.clone())
            }
            _ => err,
        }
    }

    /// Lean's place for an error in the name of a `def`, `theorem`, `opaque`, `axiom`,
    /// `inductive`, `coinductive` or `class inductive` (`Lean/Parser/Command.lean`: `recover
    /// declId skipUntilWsOrDelim`): the name's error is recovered by skipping to the next
    /// whitespace or delimiter (`(`, `)`, `:`, `{`, `}`, `|`) and the whitespace after it, and
    /// is reported there (`recoverFn` records it at the recovered position). The literal error
    /// that can stand in a name is an identifier escape `«` without `»`. Without the source
    /// text the error stays where it is.
    pub(super) fn decl_id_recovery_position(&self, err: ParseError) -> ParseError {
        const ESCAPE: &str = "unterminated identifier escape";
        if err.kind.to_string() != ESCAPE {
            return err;
        }
        let Some(index) = self.tokens.iter().position(|t| {
            t.span.start == err.span.start && matches!(&t.kind, TokenKind::Error(m) if m == ESCAPE)
        }) else {
            return err;
        };
        let keyword = index.checked_sub(1).map(|i| &self.tokens[i].kind);
        let recovering = match keyword {
            Some(
                TokenKind::Definition
                | TokenKind::Theorem
                | TokenKind::Opaque
                | TokenKind::Axiom
                | TokenKind::Inductive,
            ) => true,
            Some(TokenKind::Ident(w)) => w == "coinductive",
            _ => false,
        };
        let Some(source) = self.source.as_deref() else {
            return err;
        };
        if !recovering {
            return err;
        }
        // `Char.isWhitespace`: space, tab, carriage return, line feed.
        let space = |c: char| matches!(c, ' ' | '\t' | '\r' | '\n');
        let delimiter = |c: char| space(c) || matches!(c, '(' | ')' | ':' | '{' | '}' | '|');
        let (mut offset, mut line, mut column) = (err.span.start, err.span.line, err.span.column);
        let mut chars = source.chars().skip(offset).peekable();
        let mut skipping_name = true;
        while let Some(&c) = chars.peek() {
            if skipping_name && delimiter(c) {
                skipping_name = false;
            }
            if !skipping_name && !space(c) {
                break;
            }
            if c == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
            offset += 1;
            chars.next();
        }
        ParseError {
            span: Span::new(offset, offset, line, column),
            ..err
        }
    }

    /// Lean's place for an error at an unexpected token inside a command
    /// (`Lean/Parser/Module.lean`, `mkErrorMessage`): "if there is an unexpected token, include
    /// preceding whitespace as well as the expected token could be inserted at any of these
    /// places". The error starts where the whitespace (and comments) before the token start,
    /// right after the last token read, and ends where the token ends: an unclosed `(hp`
    /// followed by the next `theorem` is an error at the end of `(hp`, inside the declaration
    /// it belongs to, not at the next declaration. An error at the end of the input, and one
    /// that is no unexpected token (OxiLean's named outcomes), stays where it is.
    pub(super) fn lean_error_position(&self, err: ParseError) -> ParseError {
        let crate::error_impl::ParseErrorKind::UnexpectedToken { got, .. } = &err.kind else {
            return err;
        };
        if matches!(got, TokenKind::Eof) {
            return err;
        }
        let Some(index) = self
            .tokens
            .iter()
            .position(|t| t.span.start == err.span.start)
        else {
            return err;
        };
        let Some(prev) = index.checked_sub(1).map(|i| &self.tokens[i]) else {
            return err;
        };
        if prev.span.end >= err.span.start {
            return err;
        }
        let Some((line, column)) = self.line_column_at(prev) else {
            return err;
        };
        let end = err.span.end.max(err.span.start);
        ParseError {
            span: Span::new(prev.span.end, end, line, column),
            ..err
        }
    }

    /// The 1-based line and column (in characters) where `tok` ends.
    fn line_column_at(&self, tok: &Token) -> Option<(usize, usize)> {
        let Some(source) = self.source.as_deref() else {
            // Without the text: a token on one line ends on its own line.
            let width = tok.span.end.checked_sub(tok.span.start)?;
            return Some((tok.span.line, tok.span.column + width));
        };
        let mut line = tok.span.line;
        let mut column = tok.span.column;
        for c in source
            .chars()
            .skip(tok.span.start)
            .take(tok.span.end - tok.span.start)
        {
            if c == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        Some((line, column))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command errors of `src`, read the way the frontend reads a file (`span`, text).
    fn command_errors(src: &str) -> Vec<((usize, usize), String)> {
        let mut parser = Parser::from_source(src);
        let mut out = Vec::new();
        while !parser.is_eof() {
            if let Err(e) = parser.parse_decl() {
                out.push(((e.span.start, e.span.end), e.to_string()));
                parser.advance();
            }
        }
        out
    }

    /// `gk09_orelse.lean` of the step oracle: real Lean reports "unexpected token '<|>';
    /// expected command" at [48, 51) and [110, 113) (bytes; the lines are ASCII, so characters).
    #[test]
    fn a_tactic_level_orelse_is_an_error_at_leans_token() {
        let src = "theorem o1 (p : Prop) (hp : p) : p := by\n  fail <|> exact hp\n\ntheorem o2 (p : Prop) (hp : p) : p := by\n  skip <|> exact hp\n  trace_state\n  exact hp\n";
        let errors = command_errors(src);
        let spans: Vec<(usize, usize)> = errors.iter().map(|(s, _)| *s).collect();
        assert_eq!(spans, vec![(48, 51), (110, 113)], "{errors:?}");
        for (_, text) in &errors {
            assert!(
                text.ends_with("expected declaration, but got <|>"),
                "{text}"
            );
        }
    }

    /// A token the lexer reads whole keeps its own range.
    #[test]
    fn a_whole_token_keeps_its_range() {
        let errors = command_errors("theorem t : True := trivial\n:= 1\n");
        assert_eq!(
            errors.first().map(|(s, _)| *s),
            Some((28, 30)),
            "{errors:?}"
        );
    }

    #[test]
    fn the_table_has_leans_operators() {
        let symbols = lean_symbols();
        for t in ["<|>", "<|", "|>", "|>.", "<$>", "∘"] {
            assert!(symbols.iter().any(|s| s == t), "{t}");
        }
        assert!(!symbols
            .iter()
            .any(|s| s.starts_with(|c: char| c.is_alphabetic())));
    }
}
