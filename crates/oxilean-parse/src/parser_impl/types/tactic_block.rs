//! Tactic blocks: `by` and the tactic sequence after it, parsed with Lean's layout rules.
//!
//! The rules come from Lean 4.37:
//!
//! * `byTactic := leading_parser:leadPrec "by " Tactic.tacticSeqIndentGt` (`Lean/Parser/Term.lean`).
//! * `tacticSeqIndentGt := tacticSeqBracketed <|> (checkColGt >> tacticSeq1Indented) <|> empty`:
//!   the first tactic after `by` (or `·`) must be in a column past the saved position, otherwise
//!   the sequence is empty (`by` at the end of a line followed by a tactic in the command's column
//!   gives an empty block).
//! * `tacticSeq1Indented := sepByIndent tactic "; "` and
//!   `sepByIndent p sep := withPosition (sepBy (checkColGe >> p) (sep <|> checkColEq >>
//!   checkLinebreakBefore >> pushNone) allowTrailingSep)` (`Lean/Parser/Extra.lean`): the
//!   tactics are separated by `;` or by a line break before a tactic in the column of the first
//!   one, which becomes the saved position while the sequence is parsed.
//! * `tacticSeqBracketed := "{" sepByIndent tactic "; " "}"`, `tacticSeq := tacticSeqBracketed <|>
//!   tacticSeq1Indented` (no column check: the bodies of `case`, `next`, `try`, `repeat`,
//!   `all_goals`, `any_goals`, `focus`, `classical` may start on the next line in any column).
//! * Application arguments are `checkWsBefore >> checkColGt >> …` (`Lean/Parser/Term.lean`
//!   `argument`): inside a tactic an argument on a later line must be in a column past the
//!   tactic sequence (`apply h` followed by `0` in the same column is two tactics).
//! * Brackets (`(…)`, `[…]`, `⟨…⟩`, named arguments) parse their contents `withoutPosition`:
//!   no column check applies inside them.
//! * The command is parsed `withPosition` (`Lean/Parser/Module.lean`): outside brackets the
//!   saved position of a top-level `by` is the first column of its command.
//! * `t₁ <;> t₂` is `macro:1 x:tactic " <;> " y:tactic:2` (left-associative, no column check on
//!   `<;>`); `· tacs` is `cdotTk tacticSeqIndentGt`; `case`, `next`, `first`, `try`, `repeat`,
//!   `all_goals`, `any_goals`, `(tacs)` and the alternatives of `cases` / `induction` / `match`
//!   are as in `Init/Tactics.lean` and `Lean/Parser/Tactic.lean`.
//!
//! An ordinary tactic is a name followed by its arguments up to the end of the tactic (see
//! `tactic_call.rs`); the elaborator dispatches on the text.

use super::Parser;
use crate::ast_impl::{Located, SurfaceExpr};
use crate::error_impl::ParseError;
use crate::tactic_parser::block::{
    ByteRange, SeqKind, TacticBlock, TacticKind, TacticNode, TacticSeq,
};
use crate::tactic_parser::faults::{self, Fault};
use crate::tactic_parser::names::{listed, RESERVED_WORDS};
use crate::tokens::keys::token_key;
use crate::tokens::{Span, Token, TokenKind};

/// The parser fields that the layout rules of tactic blocks read (Lean's saved position and the
/// context of a tactic). They are part of the key of the term cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LayoutState {
    /// See [`Parser::position`].
    pub(crate) position: Option<usize>,
    /// See [`Parser::tactic_args`].
    pub(crate) tactic_args: bool,
    /// See [`Parser::arg_col_gt`].
    pub(crate) arg_col_gt: bool,
    /// See [`Parser::bar_ends_tactic`].
    pub(crate) bar_ends_tactic: bool,
}

impl Parser {
    /// The current layout state.
    pub(super) fn layout(&self) -> LayoutState {
        LayoutState {
            position: self.position,
            tactic_args: self.tactic_args,
            arg_col_gt: self.arg_col_gt,
            bar_ends_tactic: self.bar_ends_tactic,
        }
    }
    /// Runs `body` with `layout`, and restores the current layout afterwards whatever `body`
    /// returns.
    pub(super) fn with_layout<R>(
        &mut self,
        layout: LayoutState,
        body: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let saved = self.layout();
        self.position = layout.position;
        self.tactic_args = layout.tactic_args;
        self.arg_col_gt = layout.arg_col_gt;
        self.bar_ends_tactic = layout.bar_ends_tactic;
        let result = body(self);
        self.position = saved.position;
        self.tactic_args = saved.tactic_args;
        self.arg_col_gt = saved.arg_col_gt;
        self.bar_ends_tactic = saved.bar_ends_tactic;
        result
    }
    /// Runs `body` without a saved position (Lean's `withoutPosition`, used inside brackets).
    pub(super) fn without_position<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
        let layout = LayoutState {
            position: None,
            ..self.layout()
        };
        self.with_layout(layout, body)
    }
    /// Lean's `checkColGt` of an application argument, applied inside tactic blocks: the
    /// argument starts in a column past the saved position.
    pub(super) fn arg_column_ok(&self) -> bool {
        if !self.tactic_args && !self.arg_col_gt {
            return true;
        }
        self.col_gt()
    }
    /// Lean's `checkColGt`: the current token is in a column past the saved position (always
    /// true without a saved position).
    pub(super) fn col_gt(&self) -> bool {
        self.position
            .is_none_or(|col| self.current().span.column > col)
    }
    /// Lean's `checkColGe` against `col`.
    fn col_ge(&self, col: usize) -> bool {
        self.current().span.column >= col
    }
    /// Whether the current token is the first of the tactic combinator `<;>` (lexed as `<`, `;`,
    /// `>` with nothing between them).
    pub(super) fn at_then_combinator(&self) -> bool {
        self.then_combinator_at(self.pos)
    }
    /// Whether the token at index `i` starts a `<;>`.
    pub(super) fn then_combinator_at(&self, i: usize) -> bool {
        let (lt, semi, gt) = (self.token_at(i), self.token_at(i + 1), self.token_at(i + 2));
        lt.kind == TokenKind::Lt
            && semi.kind == TokenKind::Semicolon
            && gt.kind == TokenKind::Gt
            && lt.span.end == semi.span.start
            && semi.span.end == gt.span.start
    }
    /// Whether the token at index `i` starts a `<|>` (lexed as `<`, `|`, `>` with nothing
    /// between them).
    pub(super) fn orelse_combinator_at(&self, i: usize) -> bool {
        let (lt, bar, gt) = (self.token_at(i), self.token_at(i + 1), self.token_at(i + 2));
        lt.kind == TokenKind::Lt
            && bar.kind == TokenKind::Bar
            && gt.kind == TokenKind::Gt
            && lt.span.end == bar.span.start
            && bar.span.end == gt.span.start
    }
    /// Whether a line break separates the current token from the previous one (Lean's
    /// `checkLinebreakBefore`).
    pub(super) fn linebreak_before(&self) -> bool {
        match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.line < self.current().span.line,
            None => true,
        }
    }
    /// Whether the layout ends the tactic being read at the current token: a token on a new line
    /// in a column before the tactic sequence (the sequence ends), or in its column when it can
    /// start a tactic (the next tactic of the sequence).
    pub(super) fn layout_ends_tactic(&mut self) -> bool {
        let Some(col) = self.position else {
            return false;
        };
        if !self.linebreak_before() {
            return false;
        }
        let here = self.current().span.column;
        here < col
            || (here == col && !faults::active(Fault::NoNewlineLayout) && self.can_start_tactic())
    }

    /// Parse `by tacs` as a term.
    pub(super) fn parse_by_tactic(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let block = self.parse_tactic_block()?;
        let span = block.span.clone();
        Ok(Located::new(SurfaceExpr::ByTactic(Box::new(block)), span))
    }

    /// Parse `by` and the tactic sequence after it, with the layout rules of Lean (see the
    /// module documentation). The saved position is the one of the enclosing construct: the
    /// command's first column for a `by` outside brackets, none inside brackets.
    pub fn parse_tactic_block(&mut self) -> Result<TacticBlock, ParseError> {
        let by_index = self.pos;
        self.expect(TokenKind::By)?;
        let seq = if self.at_unterminated_comment() && !faults::active(Fault::CommentCutRead) {
            let span = self.token_at(by_index).span.clone();
            let bytes = self.byte_range(&span);
            TacticSeq {
                kind: SeqKind::Missing,
                items: Vec::new(),
                span,
                bytes,
            }
        } else {
            self.parse_seq_indent_gt()?
        };
        let last = self.pos.saturating_sub(1).max(by_index);
        let span = self.span_of_tokens(by_index, last);
        let bytes = self.byte_range(&span);
        let text = self.text_of_tokens(by_index, last);
        let cut_token = self.cut_token_after(&seq);
        Ok(TacticBlock {
            span,
            bytes,
            text,
            text_is_exact: bytes.is_some(),
            seq,
            cut_token,
        })
    }

    /// Whether the current token is the last one before a block comment that never ends.
    fn last_before_unterminated_comment(&self) -> bool {
        !self.is_eof()
            && !matches!(self.current().kind, TokenKind::Error(_))
            && matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.kind),
                Some(TokenKind::Error(msg)) if msg == super::UNTERMINATED_COMMENT
            )
    }

    /// Whether the current token is the last before a block comment that never ends and would
    /// start a later tactic of a sequence on a line of its own (see
    /// [`TacticBlock::cut_token`]): the sequence ends before it.
    fn cut_before_unterminated_comment(&mut self) -> bool {
        !faults::active(Fault::CommentCutRead)
            && self.last_before_unterminated_comment()
            && self.linebreak_before()
            && self.can_start_tactic()
    }

    /// After the sequence `seq` of a `by` block: the token Lean's partial syntax moves out of
    /// the block ([`TacticBlock::cut_token`]), consumed.
    fn cut_token_after(&mut self, seq: &TacticSeq) -> Option<Located<String>> {
        if seq.items.is_empty()
            || self.current().span.column < seq.span.column
            || !self.cut_before_unterminated_comment()
        {
            return None;
        }
        let token = self.token_arg();
        self.advance();
        Some(token)
    }

    /// Lean's `tacticSeqIndentGt`: a bracketed sequence, an indented sequence whose first tactic
    /// is past the saved position, or nothing.
    pub(super) fn parse_seq_indent_gt(&mut self) -> Result<TacticSeq, ParseError> {
        if let Some(seq) = self.unfinished_seq() {
            return Ok(seq);
        }
        if self.check(&TokenKind::LBrace) {
            return self.parse_bracketed_seq();
        }
        if self.col_gt() && self.can_start_tactic() {
            return self.parse_indented_seq();
        }
        Ok(self.empty_seq())
    }

    /// Lean's `tacticSeq` at the current token, outside any command and any term (no saved
    /// position): what [`crate::TacticParser`] reads.
    pub fn parse_tactic_sequence(&mut self) -> Result<TacticSeq, ParseError> {
        self.parse_tactic_seq()
    }

    /// The index of the current token in the parser's token stream.
    pub fn token_index(&self) -> usize {
        self.pos
    }

    /// Lean's `tacticSeq`: a bracketed or an indented sequence, without a column check. Where
    /// Lean requires a tactic and none can start, the sequence is empty.
    pub(super) fn parse_tactic_seq(&mut self) -> Result<TacticSeq, ParseError> {
        if let Some(seq) = self.unfinished_seq() {
            return Ok(seq);
        }
        if self.check(&TokenKind::LBrace) {
            return self.parse_bracketed_seq();
        }
        if self.can_start_tactic() {
            return self.parse_indented_seq();
        }
        Ok(self.empty_seq())
    }

    /// The sequence when its first token is the last one before a block comment that never ends
    /// ([`SeqKind::Unfinished`]): Lean's `tacticSeqBracketed` is tried first, whatever the column,
    /// and its token parser fails in the whitespace after the token, past the start, so no other
    /// alternative is tried. The token is consumed.
    fn unfinished_seq(&mut self) -> Option<TacticSeq> {
        if faults::active(Fault::UnfinishedSeqRead) || self.is_eof() {
            return None;
        }
        let next = self.tokens.get(self.pos + 1)?;
        if !matches!(&next.kind, TokenKind::Error(msg) if msg == super::UNTERMINATED_COMMENT) {
            return None;
        }
        let span = self.current().span.clone();
        let bytes = self.byte_range(&span);
        self.advance();
        Some(TacticSeq {
            kind: SeqKind::Unfinished,
            items: Vec::new(),
            span,
            bytes,
        })
    }

    /// An empty sequence right after the previous token.
    fn empty_seq(&self) -> TacticSeq {
        let at = match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => {
                let width = prev.span.end.saturating_sub(prev.span.start);
                Span::new(
                    prev.span.end,
                    prev.span.end,
                    prev.span.line,
                    prev.span.column + width,
                )
            }
            None => {
                let cur = &self.current().span;
                Span::new(cur.start, cur.start, cur.line, cur.column)
            }
        };
        let bytes = self.byte_range(&at);
        TacticSeq::empty(at, bytes)
    }

    /// `tacticSeq1Indented`: tactics separated by `;` or by line breaks before a tactic in the
    /// column of the first one.
    fn parse_indented_seq(&mut self) -> Result<TacticSeq, ParseError> {
        let first = self.pos;
        let col = self.current().span.column;
        let layout = LayoutState {
            position: Some(col),
            tactic_args: true,
            arg_col_gt: false,
            bar_ends_tactic: self.bar_ends_tactic,
        };
        let items = self.with_layout(layout, |p| p.parse_seq_items(col))?;
        let last = self.pos.saturating_sub(1).max(first);
        let span = self.span_of_tokens(first, last);
        let bytes = self.byte_range(&span);
        Ok(TacticSeq {
            kind: SeqKind::Indented,
            items,
            span,
            bytes,
        })
    }

    /// The tactics of a sequence whose first tactic is at the current token, in column `col`
    /// (Lean's `sepByIndent` with `allowTrailingSep`).
    fn parse_seq_items(&mut self, col: usize) -> Result<Vec<TacticNode>, ParseError> {
        let mut items = Vec::new();
        loop {
            items.push(self.parse_tactic()?);
            if self.check(&TokenKind::Semicolon) {
                self.advance();
                if self.col_ge(col) && self.can_start_tactic() {
                    continue;
                }
                // A trailing `;`: it belongs to the sequence.
                break;
            }
            if !faults::active(Fault::NoNewlineLayout)
                && self.linebreak_before()
                && self.current().span.column == col
                && self.can_start_tactic()
                && !self.cut_before_unterminated_comment()
            {
                continue;
            }
            break;
        }
        Ok(items)
    }

    /// `{ tacs }` (Lean's `tacticSeqBracketed`).
    fn parse_bracketed_seq(&mut self) -> Result<TacticSeq, ParseError> {
        let first = self.pos;
        self.expect(TokenKind::LBrace)?;
        let items = if self.can_start_tactic() {
            let col = self.current().span.column;
            let layout = LayoutState {
                position: Some(col),
                tactic_args: true,
                arg_col_gt: false,
                bar_ends_tactic: false,
            };
            self.with_layout(layout, |p| p.parse_seq_items(col))?
        } else {
            Vec::new()
        };
        self.expect(TokenKind::RBrace)?;
        let span = self.span_of_tokens(first, self.pos - 1);
        let bytes = self.byte_range(&span);
        Ok(TacticSeq {
            kind: SeqKind::Bracketed,
            items,
            span,
            bytes,
        })
    }

    /// One tactic, with the `<;>` combinators after it (`macro:1 x:tactic " <;> " y:tactic:2`:
    /// left-associative, the right operand is a single tactic).
    fn parse_tactic(&mut self) -> Result<TacticNode, ParseError> {
        let first = self.pos;
        let mut lhs = self.parse_tactic_leading()?;
        while self.at_then_combinator() {
            self.pos += 3;
            if !self.can_start_tactic() {
                return Err(self.fail_here("tactic after `<;>`"));
            }
            let rhs = self.parse_tactic_leading()?;
            lhs = self.finish_node(first, TacticKind::Then(Box::new(lhs), Box::new(rhs)));
        }
        Ok(lhs)
    }

    /// A tactic without the `<;>` after it.
    fn parse_tactic_leading(&mut self) -> Result<TacticNode, ParseError> {
        let first = self.pos;
        // Not the first tactic of a sequence (that one is `SeqKind::Unfinished`): after `;` or
        // after `<;>`.
        if self.last_before_unterminated_comment() && !faults::active(Fault::CommentCutRead) {
            self.advance();
            return Ok(self.finish_node(first, TacticKind::Bare));
        }
        if self.at_cdot() {
            self.advance();
            let body = self.parse_seq_indent_gt()?;
            return Ok(self.finish_node(first, TacticKind::Focus(body)));
        }
        match self.current().kind.clone() {
            TokenKind::LParen => {
                self.advance();
                let body = self.without_position(|p| p.parse_tactic_seq())?;
                self.expect(TokenKind::RParen)?;
                Ok(self.finish_node(first, TacticKind::Paren(body)))
            }
            TokenKind::LBrace => {
                let body = self.parse_bracketed_seq()?;
                Ok(self.finish_node(first, TacticKind::Nested(body)))
            }
            TokenKind::If => self.parse_if_tactic(),
            TokenKind::Ident(name) => match name.as_str() {
                "case" | "case'" => self.parse_case_tactic(name == "case'"),
                "next" => self.parse_next_tactic(),
                "first" => self.parse_first_tactic(),
                "try" | "repeat" | "all_goals" | "any_goals" => {
                    self.advance();
                    let body = self.parse_tactic_seq()?;
                    let kind = match name.as_str() {
                        "try" => TacticKind::Try(body),
                        "repeat" => TacticKind::Repeat(body),
                        "all_goals" => TacticKind::AllGoals(body),
                        _ => TacticKind::AnyGoals(body),
                    };
                    Ok(self.finish_node(first, kind))
                }
                _ => self.parse_tactic_call(),
            },
            _ => self.parse_tactic_call(),
        }
    }

    /// `case tag args (| tag args)* => tacs` and `case'`.
    fn parse_case_tactic(&mut self, primed: bool) -> Result<TacticNode, ParseError> {
        let first = self.pos;
        self.advance();
        let tags = self.tokens_until_fat_arrow("`=>` of `case`")?;
        let body = self.parse_tactic_seq()?;
        Ok(self.finish_node(first, TacticKind::Case { primed, tags, body }))
    }

    /// `next args => tacs`.
    fn parse_next_tactic(&mut self) -> Result<TacticNode, ParseError> {
        let first = self.pos;
        self.advance();
        let binders = self.tokens_until_fat_arrow("`=>` of `next`")?;
        let body = self.parse_tactic_seq()?;
        Ok(self.finish_node(first, TacticKind::Next { binders, body }))
    }

    /// The tokens up to a `=>` (consumed, not returned), for `case` and `next`.
    fn tokens_until_fat_arrow(
        &mut self,
        expected: &str,
    ) -> Result<Vec<Located<String>>, ParseError> {
        let mut out = Vec::new();
        loop {
            match self.current().kind {
                TokenKind::FatArrow => {
                    self.advance();
                    return Ok(out);
                }
                TokenKind::Eof
                | TokenKind::Semicolon
                | TokenKind::RParen
                | TokenKind::RBrace
                | TokenKind::RBracket
                | TokenKind::RAngle => return Err(self.fail_here(expected)),
                _ => {
                    if self.layout_ends_tactic() {
                        return Err(self.fail_here(expected));
                    }
                    out.push(self.token_arg());
                    self.advance();
                }
            }
        }
    }

    /// `first | tacs | tacs …` (Lean: `"first " withPosition((colGe "| " tacticSeq)+)`).
    fn parse_first_tactic(&mut self) -> Result<TacticNode, ParseError> {
        let first = self.pos;
        self.advance();
        if !self.check(&TokenKind::Bar) {
            return Err(self.fail_here("`|` of `first`"));
        }
        let bar_col = self.current().span.column;
        let mut alts = Vec::new();
        while self.check(&TokenKind::Bar) && self.col_ge(bar_col) {
            self.advance();
            let layout = LayoutState {
                bar_ends_tactic: true,
                ..self.layout()
            };
            alts.push(self.with_layout(layout, |p| p.parse_tactic_seq())?);
        }
        Ok(self.finish_node(first, TacticKind::First(alts)))
    }

    /// `if c then tacs else tacs` and `if h : c then tacs else tacs`; each branch is Lean's
    /// `matchRhs` (`_`, `?_`, `?x` or a tactic sequence).
    fn parse_if_tactic(&mut self) -> Result<TacticNode, ParseError> {
        let first = self.pos;
        let name_token = self.current().clone();
        self.advance();
        let mut args = Vec::new();
        let mut depth = 0usize;
        loop {
            let kind = self.current().kind.clone();
            match kind {
                TokenKind::Then if depth == 0 => break,
                TokenKind::Eof => return Err(self.fail_here("`then` of `if`")),
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::LAngle
                | TokenKind::LStrictBrace => depth += 1,
                TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
                | TokenKind::RAngle
                | TokenKind::RStrictBrace => {
                    if depth == 0 {
                        return Err(self.fail_here("`then` of `if`"));
                    }
                    depth -= 1;
                }
                _ => {}
            }
            if kind == TokenKind::By {
                let block = self.nested_block(depth)?;
                args.push(crate::tactic_parser::TacticArg::By(Box::new(block)));
                continue;
            }
            args.push(crate::tactic_parser::TacticArg::Token(self.token_arg()));
            self.advance();
        }
        args.push(crate::tactic_parser::TacticArg::Token(self.token_arg()));
        self.advance();
        args.push(self.parse_match_rhs()?);
        if self.check(&TokenKind::Else) {
            args.push(crate::tactic_parser::TacticArg::Token(self.token_arg()));
            self.advance();
            args.push(self.parse_match_rhs()?);
        } else {
            return Err(self.fail_here("`else` of `if`"));
        }
        let name = self.token_text(&name_token);
        Ok(self.finish_node(
            first,
            TacticKind::Call(crate::tactic_parser::TacticCall {
                name,
                name_span: name_token.span.clone(),
                args,
            }),
        ))
    }

    /// Lean's `matchRhs := hole <|> syntheticHole <|> tacticSeq`, as an argument.
    pub(super) fn parse_match_rhs(
        &mut self,
    ) -> Result<crate::tactic_parser::TacticArg, ParseError> {
        if let Some(hole) = self.parse_rhs_hole() {
            return Ok(crate::tactic_parser::TacticArg::Token(hole));
        }
        Ok(crate::tactic_parser::TacticArg::Seq(
            self.parse_tactic_seq()?,
        ))
    }

    /// `_`, `?_` or `?x` at the current token, consumed.
    pub(super) fn parse_rhs_hole(&mut self) -> Option<Located<String>> {
        let first = self.pos;
        match self.current().kind {
            TokenKind::Underscore => {
                let tok = self.token_arg();
                self.advance();
                Some(tok)
            }
            TokenKind::Question => {
                let next = self.peek().clone();
                let touches = next.span.start == self.current().span.end;
                if touches && matches!(next.kind, TokenKind::Underscore | TokenKind::Ident(_)) {
                    self.pos += 2;
                    let span = self.span_of_tokens(first, first + 1);
                    Some(Located::new(self.text_of_tokens(first, first + 1), span))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// A `by` block met among the tokens of a tactic, at bracket depth `depth` (inside brackets
    /// there is no saved position).
    pub(super) fn nested_block(&mut self, depth: usize) -> Result<TacticBlock, ParseError> {
        if depth > 0 {
            self.without_position(|p| p.parse_tactic_block())
        } else {
            self.parse_tactic_block()
        }
    }

    /// Whether the current token is `·` (or `.` used as it: Lean's `cdotTk := "· " <|> ". "`).
    pub(super) fn at_cdot(&self) -> bool {
        let tok = self.current();
        match &tok.kind {
            TokenKind::Dot => true,
            TokenKind::Symbol(s) => s == "·",
            TokenKind::Error(msg) => match self.source_char_at(tok.span.start) {
                Some(c) => c == '·',
                None => msg.ends_with('·'),
            },
            _ => false,
        }
    }

    /// Whether a tactic can start at the current token.
    pub(super) fn can_start_tactic(&mut self) -> bool {
        if self.at_cdot() {
            return true;
        }
        match self.current().kind.clone() {
            // A reserved word starts no tactic, nor does a declaration at the start of a line.
            TokenKind::Ident(name) => {
                let decl_line = self.linebreak_before() && self.is_decl_start();
                !(listed(RESERVED_WORDS, &name) || decl_line)
            }
            TokenKind::Have
            | TokenKind::Show
            | TokenKind::Let
            | TokenKind::Suffices
            | TokenKind::Match
            | TokenKind::If
            | TokenKind::LParen
            | TokenKind::LBrace => true,
            TokenKind::Exists => self.current_text() == "exists",
            // `open Foo in tacs` (a line-initial `open` is the command).
            TokenKind::Open => !self.linebreak_before() || self.position.is_some(),
            _ => false,
        }
    }

    /// The node of a tactic that started at token index `first` and ends at the last consumed
    /// token.
    pub(super) fn finish_node(&self, first: usize, kind: TacticKind) -> TacticNode {
        let last = self.pos.saturating_sub(1).max(first);
        let span = self.span_of_tokens(first, last);
        let bytes = self.byte_range(&span);
        let text = self.text_of_tokens(first, last);
        TacticNode {
            span,
            bytes,
            text,
            kind,
        }
    }

    /// The token at the current position as an argument.
    pub(super) fn token_arg(&self) -> Located<String> {
        let tok = self.current();
        Located::new(self.token_text(tok), tok.span.clone())
    }

    /// The text of the current token.
    fn current_text(&self) -> String {
        self.token_text(self.current())
    }

    /// The span from the start of token `first` to the end of token `last`.
    pub(super) fn span_of_tokens(&self, first: usize, last: usize) -> Span {
        let a = &self.token_at(first).span;
        let b = &self.token_at(last).span;
        Span::new(a.start, b.end.max(a.start), a.line, a.column)
    }

    /// The source character at character offset `offset`, when the source is known.
    fn source_char_at(&self, offset: usize) -> Option<char> {
        let range = self.byte_range(&Span::new(offset, offset + 1, 0, 0))?;
        self.source
            .as_deref()
            .and_then(|src| src.get(range.start..range.end))
            .and_then(|s| s.chars().next())
    }

    /// `span` in UTF-8 bytes, when the parser has the source text and the span lies in it.
    pub(super) fn byte_range(&self, span: &Span) -> Option<ByteRange> {
        let source = self.source.as_deref()?;
        let index = self.byte_index.get_or_init(|| {
            let mut index: Vec<usize> = source.char_indices().map(|(b, _)| b).collect();
            index.push(source.len());
            index
        });
        let start = *index.get(span.start)?;
        let end = *index.get(span.end)?;
        Some(ByteRange { start, end })
    }

    /// The text of a token: cut from the source when the parser has it, spelled from the token
    /// kind otherwise.
    pub(super) fn token_text(&self, tok: &Token) -> String {
        if let Some(text) = self.source_text(&tok.span) {
            return text.to_string();
        }
        spell_token(&tok.kind)
    }

    /// The source text of `span`, when the parser has the source.
    fn source_text(&self, span: &Span) -> Option<&str> {
        let range = self.byte_range(span)?;
        self.source.as_deref()?.get(range.start..range.end)
    }

    /// The text from the start of token `first` to the end of token `last`: cut from the source
    /// when the parser has it; otherwise the tokens spelled from their kinds and laid out at
    /// their lines and columns.
    pub(super) fn text_of_tokens(&self, first: usize, last: usize) -> String {
        let span = self.span_of_tokens(first, last);
        if let Some(text) = self.source_text(&span) {
            return text.to_string();
        }
        let mut out = String::new();
        let mut line = 0usize;
        let mut col = 0usize;
        for i in first..=last.max(first) {
            let Some(tok) = self.tokens.get(i) else {
                break;
            };
            if tok.kind == TokenKind::Eof {
                break;
            }
            if i > first {
                if tok.span.line > line {
                    for _ in line..tok.span.line {
                        out.push('\n');
                    }
                    for _ in 1..tok.span.column {
                        out.push(' ');
                    }
                } else if tok.span.column > col {
                    for _ in col..tok.span.column {
                        out.push(' ');
                    }
                }
            }
            out.push_str(&spell_token(&tok.kind));
            line = tok.span.line;
            col = tok.span.column + tok.span.end.saturating_sub(tok.span.start);
        }
        out
    }
}

/// The spelling of a token rebuilt from its kind (used when the source text is not known).
pub(crate) fn spell_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Nat(n) => n.to_string(),
        TokenKind::Float(v) => v.to_string(),
        TokenKind::String(s) => format!("{:?}", s),
        TokenKind::Char(c) => format!("{:?}", c),
        TokenKind::NameLit(s) => format!("`{}", s),
        TokenKind::Error(msg) => match msg.strip_prefix("unexpected character: ") {
            Some(c) => c.to_string(),
            None => match crate::tokens::lean_table::unread_token_in(msg) {
                Some(token) => token.to_string(),
                None => msg.clone(),
            },
        },
        TokenKind::Eof => String::new(),
        other => match token_key(other) {
            Some(key) => key.to_string(),
            None => other.to_string(),
        },
    }
}
