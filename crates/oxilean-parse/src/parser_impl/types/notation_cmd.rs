//! Notation commands inside a file (D10).
//!
//! A notation command (`notation`, `infix`, `infixl`, `infixr`, `prefix`,
//! `postfix`, optionally `scoped`, `scoped[NS]` or `local`) is cut from the
//! source and given to the command reader ([`SyntaxEnv::add_command_from`]),
//! the same reader that builds the core environment. It then takes effect for
//! the rest of the file: the tokens after it are lexed again with the new
//! token table, as Lean's tokenizer reads each command with the table of the
//! environment before it. `namespace`, `section`, `end` and `open` change
//! which scoped and local notations are active (module `scopes`); the rest of
//! the file is lexed again after them when the set of active tokens changed.
//!
//! Re-lexing needs the source text: a parser made with
//! [`Parser::from_source`] or [`Parser::from_source_with_env`] has it. A
//! parser made from tokens alone ([`Parser::new`], [`Parser::with_env`])
//! still tracks the scopes, but reports a notation command as an error,
//! since it cannot read its text.

use std::sync::Arc;

use super::Parser;
use crate::ast_impl::{AstNotationKind, Decl, Located};
use crate::error_impl::ParseError;
use crate::notation_system::{NotationKind, Origin, SyntaxEnv};
use crate::tokens::{Span, Token, TokenKind};

/// The command words of the notation commands the reader reads.
const NOTATION_WORDS: &[&str] = &["notation", "infix", "infixl", "infixr", "prefix", "postfix"];

impl Parser {
    /// A parser over `src`, in the core syntax environment, that applies the
    /// notation commands of the file to the rest of it.
    pub fn from_source(src: &str) -> Parser {
        Parser::from_source_with_env(src, &SyntaxEnv::core())
    }
    /// [`Parser::from_source`] starting from the environment `env`.
    pub fn from_source_with_env(src: &str, env: &SyntaxEnv) -> Parser {
        let tokens = crate::Lexer::with_env(src, env).tokenize();
        let mut parser = Parser::with_env(tokens, env);
        parser.source = Some(Arc::from(src));
        parser
    }
    /// Whether a notation command starts at token `i`: a command word (with
    /// `scoped`, `scoped[NS]` or `local` before it) followed by what such a
    /// command continues with (`:`, a string, `(`, or an identifier for
    /// `notation`).
    pub(super) fn notation_command_at(&self, i: usize) -> bool {
        let word_at = |j: usize| match &self.token_at(j).kind {
            TokenKind::Ident(w) => NOTATION_WORDS.contains(&w.as_str()).then_some(w.clone()),
            _ => None,
        };
        let mut j = i;
        if let TokenKind::Ident(w) = &self.token_at(j).kind {
            if w == "local" {
                j += 1;
            } else if w == "scoped" {
                j += 1;
                if self.token_at(j).kind == TokenKind::LBracket
                    && matches!(self.token_at(j + 1).kind, TokenKind::Ident(_))
                    && self.token_at(j + 2).kind == TokenKind::RBracket
                {
                    j += 3;
                }
            }
        }
        let Some(word) = word_at(j) else {
            return false;
        };
        match &self.token_at(j + 1).kind {
            TokenKind::Colon | TokenKind::String(_) | TokenKind::LParen => true,
            TokenKind::Ident(_) => word == "notation",
            _ => false,
        }
    }
    /// Parse a notation command at the current token and register it.
    pub(super) fn parse_notation_command(&mut self) -> Result<Located<Decl>, ParseError> {
        let start_index = self.pos;
        let start = self.current().span.clone();
        // The items end at the first `=>` outside parentheses.
        let mut depth = 0usize;
        loop {
            match &self.current().kind {
                TokenKind::Eof => return Err(self.fail_here("`=>` of the notation command")),
                TokenKind::LParen | TokenKind::LBracket => depth += 1,
                TokenKind::RParen | TokenKind::RBracket => depth = depth.saturating_sub(1),
                TokenKind::FatArrow if depth == 0 => break,
                _ => {}
            }
            if self.pos > start_index && self.at_decl_line_start() {
                return Err(self.fail_here("`=>` of the notation command"));
            }
            self.advance();
        }
        self.advance();
        // The right-hand side is a term, and the command ends where it does
        // (Lean: `=> term`, then the next command). A right-hand side that
        // does not parse, or that stops before the next command, makes the
        // command an error, and nothing is registered: its extent would be a
        // guess, and a shorter expansion would be a different notation.
        self.parse_expr()?;
        if !self.at_command_boundary() {
            return Err(self.fail_here("the end of the notation command"));
        }
        let end_index = self.pos.saturating_sub(1);
        let end = self.token_at(end_index).span.clone();
        let Some(src) = self.source.clone() else {
            return Err(crate::error_impl::other_error(
                "a notation command needs the source text: build the parser with \
                 `Parser::from_source`",
                start,
            ));
        };
        let text: String = src
            .chars()
            .skip(start.start)
            .take(end.end.saturating_sub(start.start))
            .collect();
        let origin = Origin::Source {
            file: String::new(),
            line: start.line,
        };
        let tokens_before = self.env.tokens();
        let def = match self.env.add_command_from(&text, origin) {
            Ok(def) => def,
            Err(e) => {
                // The command's extent is known: stand on its last token, so
                // that a driver that skips the token of an error goes on with
                // the next command instead of losing its first token.
                self.pos = end_index;
                return Err(crate::error_impl::other_error(e.to_string(), start));
            }
        };
        self.memo.clear();
        if self.env.tokens() != tokens_before {
            self.relex_from(end_index + 1);
        }
        let kind = match def.kind {
            NotationKind::Infixl => AstNotationKind::Infixl,
            NotationKind::Infix => AstNotationKind::Infix,
            NotationKind::Infixr => AstNotationKind::Infixr,
            NotationKind::Prefix => AstNotationKind::Prefix,
            NotationKind::Postfix => AstNotationKind::Postfix,
            NotationKind::Notation => AstNotationKind::Notation,
        };
        Ok(Located::new(
            Decl::NotationDecl {
                kind,
                prec: Some(def.prec),
                name: def.name.clone(),
                notation: text,
            },
            start.merge(&end),
        ))
    }
    /// Whether a command ends before the current token: the end of the
    /// input, or the start of the next command (a declaration or another
    /// command, `end`, a doc comment).
    fn at_command_boundary(&self) -> bool {
        self.is_eof()
            || self.is_decl_start()
            || self.check(&TokenKind::End)
            || matches!(self.current().kind, TokenKind::DocComment(_))
    }
    /// Whether the current token starts a line and a declaration.
    fn at_decl_line_start(&self) -> bool {
        let starts_line = match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.line < self.current().span.line,
            None => true,
        };
        starts_line && self.is_decl_start_at(self.pos)
    }
    /// Lex the source again from token `i` on, with the current environment.
    /// Token `i` starts where it did: the text before it is read already,
    /// and whitespace and comments do not depend on the token table.
    pub(super) fn relex_from(&mut self, i: usize) {
        let Some(src) = self.source.clone() else {
            return;
        };
        let Some(first) = self.tokens.get(i) else {
            return;
        };
        let Span {
            start,
            line,
            column,
            ..
        } = first.span.clone();
        let fresh: Vec<Token> =
            crate::Lexer::with_env_at(&src, &self.env, start, line, column).tokenize();
        self.tokens.truncate(i);
        self.tokens.extend(fresh);
        self.memo.clear();
    }
}
