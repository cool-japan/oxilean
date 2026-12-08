//! [`TacticParser`]: tactic sequences from a token slice, as the semantic view [`TacticExpr`].
//!
//! There is one tactic parser: the tactic-block parser of the term parser
//! (`parser_impl/types/tactic_block.rs`). [`TacticParser`] runs it over its tokens and converts
//! the result with [`super::view`]; [`TacticParser::parse_tree`] returns the parsed sequence
//! itself.

use super::block::{TacticBlock, TacticSeq};
use super::types::TacticExpr;
use super::view::{end_span, ViewTokens};
use crate::error_impl::ParseError;
use crate::{Parser, Token, TokenKind};

/// Parser for tactic expressions over a slice of tokens (as the lexer produces them).
pub struct TacticParser<'a> {
    pub(super) tokens: &'a [Token],
    pub(super) pos: usize,
}

impl<'a> TacticParser<'a> {
    /// Create a new tactic parser at the first token of `tokens`.
    pub fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    /// The index of the next token to read.
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Parse a tactic sequence (Lean's `tacticSeq`: tactics separated by `;` or laid out on
    /// lines at the column of the first one, or `{ … }`) and return its semantic view.
    pub fn parse(&mut self) -> Result<TacticExpr, ParseError> {
        let seq = self.parse_tree()?;
        Ok(TacticExpr::from_seq(
            &seq,
            &ViewTokens::new(self.tokens),
            false,
        ))
    }

    /// [`TacticParser::parse`], with every tactic wrapped in [`TacticExpr::Located`] (the line
    /// and column of its first token, and its name).
    pub fn parse_located(&mut self) -> Result<TacticExpr, ParseError> {
        let seq = self.parse_tree()?;
        Ok(TacticExpr::from_seq(
            &seq,
            &ViewTokens::new(self.tokens),
            true,
        ))
    }

    /// Parse `by tacs` (Lean's `byTactic`) and return the view of its tactics.
    pub fn parse_by_block(&mut self) -> Result<TacticExpr, ParseError> {
        let block = self.parse_block_tree()?;
        Ok(TacticExpr::from_seq(
            &block.seq,
            &ViewTokens::new(self.tokens),
            false,
        ))
    }

    /// Parse a tactic sequence and return it as the tactic-block parser gives it.
    pub fn parse_tree(&mut self) -> Result<TacticSeq, ParseError> {
        self.run(|p| p.parse_tactic_sequence())
    }

    /// Parse `by tacs` and return the block as the tactic-block parser gives it.
    pub fn parse_block_tree(&mut self) -> Result<TacticBlock, ParseError> {
        self.run(|p| p.parse_tactic_block())
    }

    /// Runs `body` with a term parser over the remaining tokens (an `Eof` added when the slice
    /// has none) and moves past the tokens it read.
    fn run<R>(
        &mut self,
        body: impl FnOnce(&mut Parser) -> Result<R, ParseError>,
    ) -> Result<R, ParseError> {
        let rest = self.tokens.get(self.pos..).unwrap_or_default();
        let mut tokens: Vec<Token> = rest.to_vec();
        if tokens.last().is_none_or(|t| t.kind != TokenKind::Eof) {
            tokens.push(Token::new(TokenKind::Eof, end_span(rest)));
        }
        let mut parser = Parser::new(tokens);
        let result = body(&mut parser)?;
        self.pos = (self.pos + parser.token_index()).min(self.tokens.len());
        Ok(result)
    }
}
