//! `do` blocks with Lean's layout (`Lean/Parser/Do.lean`).
//!
//! `"do " doSeq`, where `doSeq := doSeqBracketed <|> doSeqIndent`:
//!
//! * `doSeqIndent := many1Indent doSeqItem` and `many1Indent p := withPosition (many1
//!   (checkColGe >> p))` (`Lean/Parser/Extra.lean`): the position is saved at the first element,
//!   every element starts in that column or to its right, and an application argument inside an
//!   element must stand in a column past it (`checkColGt` of `argument`). So a line that starts
//!   in the column of the first element is the next element, and a line that starts left of it
//!   ends the block.
//! * `doSeqItem := doElem >> optional "; "`: a `;` may follow an element.
//! * `doSeqBracketed := "{" >> withoutPosition (many1 doSeqItem) >> "}"`.
//!
//! The elements OxiLean reads into terms are `let x := e`, `let x : T := e`, `let x ← e`,
//! `let x : T ← e`, `let ⟨…⟩ := e` / `← e`, `x ← e`, `return e` and a term (`doExpr`, a nested
//! `do`). Every other element of Lean's grammar (`for … in`, `while`, `repeat`, `unless`, `if`,
//! `match` (except an `if`/`match` whose branches are terms, read as that term),
//! `try … catch … finally`, `let mut`, `let rec`, a reassignment `x := e`, `have`,
//! `break`, `continue`, `return` without a value, a `let` with an alternative `| …`) is read
//! only as far as its extent goes by Lean's layout, as [`DoAction::Unread`] naming it: the
//! block is read to its end (nothing after it is taken for a new command, nothing of it is
//! taken for an argument of the element before), and the elaborator gives the `do` block the
//! named outcome instead of elaborating a part of it.

use super::tactic_block::LayoutState;
use super::Parser;
use crate::ast_impl::{DoAction, Located, SurfaceExpr};
use crate::error_impl::ParseError;
use crate::tokens::TokenKind;

/// The words after which a line in the column of the block (or right of it) still belongs to
/// the element before: `if … else`, `try … catch … finally`.
const ELEMENT_CONTINUATIONS: &[&str] = &["catch", "finally"];

impl Parser {
    /// Parse a `do` block: `do { item; …; item }` or `do` and its elements by Lean's layout
    /// (see the module documentation).
    pub(super) fn parse_do(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Do)?;
        let actions = if self.consume(TokenKind::LBrace) {
            let actions = self.without_position(|p| p.parse_do_seq_bracketed())?;
            self.expect(TokenKind::RBrace)?;
            actions
        } else {
            self.parse_do_seq_indent()?
        };
        let end = self.last_span();
        Ok(Located::new(SurfaceExpr::Do(actions), start.merge(&end)))
    }

    /// `many1 doSeqItem` up to the closing `}`.
    fn parse_do_seq_bracketed(&mut self) -> Result<Vec<DoAction>, ParseError> {
        let mut actions = Vec::new();
        loop {
            actions.push(self.parse_do_item(None)?);
            self.consume(TokenKind::Semicolon);
            if self.check(&TokenKind::RBrace) || self.is_eof() {
                return Ok(actions);
            }
        }
    }

    /// `many1Indent doSeqItem`: the elements in the column of the first one.
    fn parse_do_seq_indent(&mut self) -> Result<Vec<DoAction>, ParseError> {
        let column = self.current().span.column;
        let layout = LayoutState {
            position: Some(column),
            arg_col_gt: true,
            ..self.layout()
        };
        self.with_layout(layout, |p| {
            let mut actions = Vec::new();
            loop {
                actions.push(p.parse_do_item(Some(column))?);
                p.consume(TokenKind::Semicolon);
                if !p.do_item_follows(column) {
                    return Ok(actions);
                }
            }
        })
    }

    /// Whether the next element of a block whose elements stand in `column` starts at the current
    /// token (`checkColGe` and an element that can start there).
    fn do_item_follows(&mut self, column: usize) -> bool {
        if self.is_eof() || self.current().span.column < column {
            return false;
        }
        if self.linebreak_before() && self.is_decl_start() {
            return false;
        }
        if matches!(
            self.current().kind,
            TokenKind::Else | TokenKind::Then | TokenKind::End | TokenKind::DocComment(_)
        ) {
            return false;
        }
        // The keywords of the elements OxiLean reads (`return` is no term of its parser).
        matches!(self.current().kind, TokenKind::Return | TokenKind::Let)
            || self.unread_do_element().is_some()
            || self.can_start_expr()
    }

    /// One element: an element OxiLean reads into a term, or the extent of one it does not read.
    /// `column`: the column of the block's elements (`None` inside `{ … }`).
    fn parse_do_item(&mut self, column: Option<usize>) -> Result<DoAction, ParseError> {
        if let Some(what) = self.unread_do_element() {
            if let Some(term) = self.term_reading_of_element(what, column) {
                return Ok(DoAction::Expr(term));
            }
            return Ok(self.skip_do_element(what, column));
        }
        let start = self.pos;
        match self.parse_do_action() {
            // `let x ← e | alt`, `let some x := e | alt` (`doLetElse`, `doLetArrow` with an
            // alternative): the alternative belongs to the element.
            Ok(_) if self.check(&TokenKind::Bar) && self.token_at(start).kind == TokenKind::Let => {
                self.pos = start;
                Ok(self.skip_do_element(LET_ALTERNATIVE, column))
            }
            Ok(action) => Ok(action),
            Err(e) => {
                if self.token_at(start).kind == TokenKind::Let
                    && self.element_has_alternative(start, column)
                {
                    self.pos = start;
                    return Ok(self.skip_do_element(LET_ALTERNATIVE, column));
                }
                Err(e)
            }
        }
    }

    /// `doIf` / `doMatch` whose branches are terms: Lean's `do` gives `if c then a else b` (and a
    /// `match` with term right-hand sides) the meaning of the term `if`/`match` with those
    /// branches, as each branch is a `doSeq` of one `doExpr`. The element is read as that term
    /// when the term parser reads it to the element's end (a `;`, a closing bracket, the end, a
    /// line in the block's column or left of it) and no `←` stands in it (a nested action
    /// `(← e)` runs inside its branch in `doIf`, but before the whole term in a `doExpr`).
    /// Otherwise (an `if` without `else`, a branch with `let`, `return` or several elements)
    /// `None`, and the element is named as not read.
    fn term_reading_of_element(
        &mut self,
        what: &str,
        column: Option<usize>,
    ) -> Option<Located<SurfaceExpr>> {
        if what != "if" && what != "match" {
            return None;
        }
        let start = self.pos;
        let read = self.parse_expr().ok().filter(|_| {
            let ends = self.is_eof()
                || matches!(
                    self.current().kind,
                    TokenKind::Semicolon | TokenKind::RParen | TokenKind::RBrace
                )
                || (self.linebreak_before()
                    && column.is_some_and(|c| self.current().span.column <= c));
            ends && (start..self.pos).all(|i| self.token_at(i).kind != TokenKind::LeftArrow)
        });
        if read.is_none() {
            self.pos = start;
        }
        read
    }

    /// The element of Lean's `do` grammar at the current token that OxiLean does not read into a
    /// term, by its name (`None` for the elements it reads).
    fn unread_do_element(&self) -> Option<&'static str> {
        let next = &self.peek().kind;
        match &self.current().kind {
            TokenKind::If => Some("if"),
            TokenKind::Match => Some("match"),
            TokenKind::Have => Some("have"),
            TokenKind::Let => match next {
                TokenKind::Ident(w) if w == "mut" => Some("let mut"),
                TokenKind::Ident(w) if w == "rec" => Some("let rec"),
                _ => None,
            },
            TokenKind::Return if self.return_has_no_value() => Some("return"),
            TokenKind::Ident(word) => match word.as_str() {
                "for" => Some("for … in"),
                "while" => Some("while"),
                "unless" => Some("unless"),
                "repeat" => Some("repeat"),
                "try" => Some("try"),
                "break" => Some("break"),
                "continue" => Some("continue"),
                "dbg_trace" => Some("dbg_trace"),
                "assert" if *next == TokenKind::Bang => Some("assert!"),
                // `x := e` (`doReassign`).
                _ if *next == TokenKind::Assign => Some("reassignment `:=`"),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether the `return` at the current token has no value (`return` alone is `return ()`):
    /// the next token is on another line, closes a bracket, or is the end.
    fn return_has_no_value(&self) -> bool {
        let next = self.peek();
        next.span.line != self.current().span.line
            || matches!(
                next.kind,
                TokenKind::Eof
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::RBrace
                    | TokenKind::RAngle
                    | TokenKind::Semicolon
            )
    }

    /// Whether the element of the block that starts at token `start` has a `|` at its bracket
    /// depth (an alternative of a `let`).
    fn element_has_alternative(&self, start: usize, column: Option<usize>) -> bool {
        let mut i = start + 1;
        let mut depth = 0usize;
        loop {
            let tok = self.token_at(i);
            if tok.kind == TokenKind::Eof {
                return false;
            }
            let new_line = self.token_at(i - 1).span.line < tok.span.line;
            if depth == 0 && new_line && column.is_some_and(|c| tok.span.column <= c) {
                return false;
            }
            match tok.kind {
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
                        return false;
                    }
                    depth -= 1;
                }
                TokenKind::Bar if depth == 0 => return true,
                _ => {}
            }
            i += 1;
        }
    }

    /// Read the element at the current token as far as its extent goes and name it: up to the
    /// first token at its bracket depth that starts a line in the column of the block or left of
    /// it (the next element, or the end of the block), except the words that continue it there
    /// (`else`, `catch`, `finally`, the `|` of an alternative), and up to a bracket that closes
    /// around the block.
    fn skip_do_element(&mut self, what: &str, column: Option<usize>) -> DoAction {
        let first = self.current().span.clone();
        let mut last = first.clone();
        let mut depth = 0usize;
        self.advance();
        while !self.is_eof() {
            let tok = self.current().clone();
            if depth == 0 && self.linebreak_before() {
                if self.is_decl_start() {
                    break;
                }
                if let Some(col) = column {
                    let continues = match &tok.kind {
                        TokenKind::Else => tok.span.column >= col,
                        TokenKind::Bar => tok.span.column == col,
                        TokenKind::Ident(w) => {
                            ELEMENT_CONTINUATIONS.contains(&w.as_str()) && tok.span.column >= col
                        }
                        _ => false,
                    };
                    if tok.span.column <= col && !continues {
                        break;
                    }
                }
            }
            match tok.kind {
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
                        break;
                    }
                    depth -= 1;
                }
                // Inside `{ … }` the elements are separated by `;` only.
                TokenKind::Semicolon if depth == 0 && column.is_none() => break,
                _ => {}
            }
            last = tok.span.clone();
            self.advance();
        }
        DoAction::Unread(Located::new(what.to_string(), first.merge(&last)))
    }
}

/// The name of a `let` with an alternative.
const LET_ALTERNATIVE: &str = "let … | …";
