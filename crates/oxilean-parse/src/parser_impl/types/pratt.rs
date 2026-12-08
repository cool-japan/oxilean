//! The term parser (D6): a Pratt parser with Lean's rules
//! (`Lean/Parser/Basic.lean`, `prattParser`).
//!
//! A term at precedence `prec` is one leading form followed by a loop of
//! trailing forms. The candidates for a position are the builtin forms that
//! start with the current token and the active notations indexed by the
//! token's key (see [`crate::tokens::keys::token_key`]); one rule chooses
//! among them, Lean's longest match: every candidate runs from the same
//! state, and the one that ends furthest wins, a success over an error at
//! the same place, a higher priority over a lower one, and on a full tie the
//! builtin form or the earlier registration (the tie is counted, Lean would
//! build a choice node).
//!
//! * A leading form of precedence `p` applies when `p >= prec` (Lean's
//!   `checkPrec`); afterwards the left-hand-side precedence is `p`.
//! * A trailing form of precedence `p` whose left operand has precedence
//!   `l` applies when `p >= prec` and the current left-hand-side precedence
//!   is at least `l` (`checkLhsPrec`); afterwards it is `p`.
//! * The trailing loop ends when every candidate fails without consuming a
//!   token; a candidate that fails after consuming is an error.
//!
//! The builtin forms keep OxiLean's term syntax with Lean's precedences:
//! identifiers, literals, sorts, `fun`, `_`, `?`, brackets at `max`;
//! `∀ ∃ let have show suffices match if by calc` at `lead`; `do` at `arg`.
//! Application is the trailing form `lead` / left `max` with arguments at
//! `arg`; the arrow `→` applies at precedence 25 or below with its right side
//! at 25; projection `e.f` (no whitespace around the dot) is at `max`.

use super::*;
use crate::notation_system::{
    prec, prio, NotationDef, NotationItem, NotationRef, Origin, Registered, TreeShape,
};
use crate::tokens::keys::token_key;
use std::sync::Arc;

/// What a candidate produced: the term and the new left-hand-side
/// precedence.
type Parsed = (Located<SurfaceExpr>, u32);

/// A candidate at one position.
#[derive(Clone)]
enum Candidate {
    /// A builtin leading form (`parse_primary`) of the given precedence.
    Primary(u32),
    /// Application (trailing).
    App,
    /// The arrow `→` (trailing).
    Arrow,
    /// Projection `.f` (trailing).
    Proj,
    /// A notation of the environment.
    Notation(Registered),
}

impl Candidate {
    /// What a tie reports: the notation's name, expansion and origin, or
    /// the builtin form.
    fn name(&self) -> String {
        match self {
            Candidate::Primary(_) => "builtin term".to_string(),
            Candidate::App => "application".to_string(),
            Candidate::Arrow => "arrow".to_string(),
            Candidate::Proj => "projection".to_string(),
            Candidate::Notation(reg) => {
                let origin = match &reg.def.origin {
                    Origin::Core { file, line } | Origin::Source { file, line } => {
                        format!("{file}:{line}")
                    }
                    Origin::Text => "text".to_string(),
                };
                format!(
                    "{} => {} ({origin})",
                    reg.def.name,
                    reg.def.expansion.text()
                )
            }
        }
    }

    fn priority(&self) -> u32 {
        match self {
            Candidate::Notation(reg) => reg.def.priority,
            Candidate::Primary(_) | Candidate::App | Candidate::Arrow | Candidate::Proj => {
                prio::DEFAULT
            }
        }
    }
}

/// A full tie between candidates at one position (Lean's `choice` node).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ambiguity {
    /// The source offset (char) where the tied candidates start.
    pub offset: usize,
    /// The candidate the parser kept (a notation's name, or the builtin
    /// form).
    pub chosen: String,
    /// The candidates that tied with it.
    pub tied: Vec<String>,
}

/// The outcome of one candidate, with the state it ended in.
struct Outcome {
    result: Result<Parsed, ParseError>,
    pos: usize,
    /// The ties recorded while the candidate ran.
    ambiguities: Vec<Ambiguity>,
    /// The source position (char offset) the candidate reached: the start
    /// of the next token after a success, the start of the error's span
    /// after a failure.
    reach: usize,
}

/// The key of the term cache: token position, precedence, and every parser
/// field a term parse reads (`no_arrow`, `instance_method_col`,
/// `leading_prec`, and the layout state of tactic blocks: `position`,
/// `tactic_args`, `bar_ends_tactic`).
pub(in crate::parser_impl) type MemoKey = (
    usize,
    u32,
    bool,
    Option<usize>,
    u32,
    super::tactic_block::LayoutState,
);

/// A cached term parse: its result, the position it ended at and the ties
/// it recorded.
pub(in crate::parser_impl) struct MemoEntry {
    result: Result<Located<SurfaceExpr>, ParseError>,
    end: usize,
    ambiguities: Vec<Ambiguity>,
}

impl Parser {
    /// Parse a term at precedence `min_prec` (Lean's `termParser prec`).
    /// The parse is a function of the key below, so it is cached.
    pub(super) fn parse_expr_prec(
        &mut self,
        min_prec: u32,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let key: MemoKey = (
            self.pos,
            min_prec,
            self.no_arrow,
            self.instance_method_col,
            self.leading_prec,
            self.layout(),
        );
        if let Some(hit) = self.memo.get(&key) {
            self.pos = hit.end;
            self.ambiguities.extend(hit.ambiguities.iter().cloned());
            return hit.result.clone();
        }
        let amb0 = self.ambiguities.len();
        let result = self
            .parse_leading(min_prec)
            .and_then(|(expr, lhs_prec)| self.parse_trailing(expr, lhs_prec, min_prec));
        let entry = MemoEntry {
            result: result.clone(),
            end: self.pos,
            ambiguities: self.ambiguities.get(amb0..).unwrap_or_default().to_vec(),
        };
        self.memo.insert(key, entry);
        result
    }

    /// The source offset of the current token.
    fn offset_here(&self) -> usize {
        self.current().span.start
    }

    /// The error of a failure at the current token, without consuming it.
    pub(super) fn fail_here(&self, expected: &str) -> ParseError {
        ParseError::unexpected(
            vec![expected.to_string()],
            self.current().kind.clone(),
            self.current().span.clone(),
        )
    }

    /// Whether the current identifier text is a token of the environment
    /// (then it is only read by the notations that use it). The first part
    /// of a longer dotted identifier is not: see
    /// [`Parser::ident_continues_dotted`].
    pub(super) fn ident_is_token(&self, name: &str) -> bool {
        self.env.is_token(name) && !self.ident_continues_dotted()
    }

    /// Whether the identifier at the current token is the first part of a
    /// dotted identifier (`π.x`): the lexer emits a dotted identifier as
    /// `π` `.` `x` with touching spans. The lexer has already compared the
    /// whole dotted identifier with the longest token at its start, as Lean's
    /// tokenizer does (`identFn` / `isToken`), and the identifier was longer,
    /// so its first part is a name even when it is a token on its own
    /// (`notation "π" => …` makes `π` a token, `π.x` stays one identifier).
    /// A field index after the dot (`π.1`) is no continuation: Lean's
    /// identifier ends before it, and the token `π` wins.
    pub(super) fn ident_continues_dotted(&self) -> bool {
        if !matches!(self.current().kind, TokenKind::Ident(_)) {
            return false;
        }
        let cur = &self.current().span;
        let dot = self.peek();
        let next = self.peek2();
        dot.kind == TokenKind::Dot
            && dot.span.start == cur.end
            && next.span.start == dot.span.end
            && matches!(next.kind, TokenKind::Ident(_))
    }

    /// The precedence of the builtin leading form at the current token, if
    /// there is one.
    fn builtin_leading_prec(&mut self) -> Option<u32> {
        let kind = self.current().kind.clone();
        Some(match kind {
            TokenKind::Ident(name) => {
                if self.ident_is_token(&name) {
                    return None;
                }
                // The parts of a declaration after its body (`termination_by`, `decreasing_by`,
                // `deriving`, …) are keywords of Lean: no term starts with them.
                if super::lean_continuations::continuations()
                    .get(name.as_str())
                    .is_some_and(|r| r.declaration)
                {
                    return None;
                }
                // Inside a tactic block Lean's reserved words (`at`, `using`, …) are keywords
                // that end the term (`rw [h] at h'`, `change t at h`).
                if self.tactic_args
                    && crate::tactic_parser::names::listed(
                        crate::tactic_parser::names::RESERVED_WORDS,
                        &name,
                    )
                {
                    return None;
                }
                if name == "calc" && self.calc_chain_follows() {
                    prec::LEAD
                } else {
                    prec::MAX
                }
            }
            TokenKind::Nat(_)
            | TokenKind::String(_)
            | TokenKind::Float(_)
            | TokenKind::Char(_)
            | TokenKind::Type
            | TokenKind::Prop
            | TokenKind::Sort
            | TokenKind::Fun
            | TokenKind::Underscore
            | TokenKind::Question
            | TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::LAngle => prec::MAX,
            TokenKind::Forall
            | TokenKind::Exists
            | TokenKind::Let
            | TokenKind::If
            | TokenKind::Match
            | TokenKind::Have
            | TokenKind::Suffices
            | TokenKind::Show
            | TokenKind::By => prec::LEAD,
            TokenKind::Do => prec::ARG,
            // `Σ` / `Σ'` (Lean's `leadPrec` macros of `Init/NotationExtra.lean`).
            TokenKind::Symbol(_) if self.sigma_combinator().is_some() => prec::LEAD,
            // No builtin leading form (a notation keyed by the token may
            // still start a term).
            TokenKind::Axiom
            | TokenKind::Definition
            | TokenKind::Theorem
            | TokenKind::Lemma
            | TokenKind::Opaque
            | TokenKind::Inductive
            | TokenKind::Structure
            | TokenKind::Class
            | TokenKind::Instance
            | TokenKind::Namespace
            | TokenKind::Section
            | TokenKind::Variable
            | TokenKind::Variables
            | TokenKind::Parameter
            | TokenKind::Parameters
            | TokenKind::Constant
            | TokenKind::Constants
            | TokenKind::End
            | TokenKind::Import
            | TokenKind::Export
            | TokenKind::Open
            | TokenKind::Attribute
            | TokenKind::Return
            | TokenKind::In
            | TokenKind::Then
            | TokenKind::Else
            | TokenKind::With
            | TokenKind::Where
            | TokenKind::From
            | TokenKind::Arrow
            | TokenKind::FatArrow
            | TokenKind::And
            | TokenKind::Or
            | TokenKind::Not
            | TokenKind::Iff
            | TokenKind::Eq
            | TokenKind::Ne
            | TokenKind::Lt
            | TokenKind::Le
            | TokenKind::Gt
            | TokenKind::Ge
            | TokenKind::RParen
            | TokenKind::LBrace
            | TokenKind::RBrace
            | TokenKind::RBracket
            | TokenKind::RAngle
            | TokenKind::LStrictBrace
            | TokenKind::RStrictBrace
            | TokenKind::Comma
            | TokenKind::Colon
            | TokenKind::Semicolon
            | TokenKind::Dot
            | TokenKind::DotDot
            | TokenKind::Bar
            | TokenKind::At
            | TokenKind::Hash
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Percent
            | TokenKind::Caret
            | TokenKind::Assign
            | TokenKind::AndAnd
            | TokenKind::OrOr
            | TokenKind::BangEq
            | TokenKind::Bang
            | TokenKind::LeftArrow
            | TokenKind::Symbol(_)
            | TokenKind::NameLit(_)
            | TokenKind::DocComment(_)
            | TokenKind::InterpolatedString(_)
            | TokenKind::Eof
            | TokenKind::Error(_) => return None,
        })
    }

    /// The leading candidates at the current token.
    fn leading_candidates(&mut self) -> Vec<Candidate> {
        let mut out = Vec::new();
        if let Some(p) = self.builtin_leading_prec() {
            out.push(Candidate::Primary(p));
        }
        if self.ident_continues_dotted() {
            // The first part of a dotted identifier is no token.
            return out;
        }
        if let Some(key) = token_key(&self.current().kind) {
            for reg in self.env.leading(key) {
                out.push(Candidate::Notation(reg));
            }
        }
        out
    }

    /// Whether a term can start at the current token (some leading form or
    /// notation is indexed by it).
    pub(super) fn can_start_expr(&mut self) -> bool {
        if self.builtin_leading_prec().is_some() {
            return true;
        }
        token_key(&self.current().kind).is_some_and(|key| self.env.has_leading(key))
    }

    /// The leading form of a term at precedence `prec`.
    fn parse_leading(&mut self, prec: u32) -> Result<Parsed, ParseError> {
        let candidates = self.leading_candidates();
        if candidates.is_empty() {
            return Err(self.fail_here("expression"));
        }
        self.longest_match(&candidates, None, prec)
    }

    /// The trailing loop.
    pub(super) fn parse_trailing(
        &mut self,
        mut expr: Located<SurfaceExpr>,
        mut lhs_prec: u32,
        prec: u32,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        loop {
            // Nothing trails a `by` block: its tactic sequence reads every token a tactic can
            // take, and what is left (`skip <|> …`, a stray `<`) is not continued as a term
            // (real Lean: "unexpected token '<|>'; expected command").
            if self.is_eof() || matches!(expr.value, SurfaceExpr::ByTactic(_)) {
                return Ok(expr);
            }
            let candidates = self.trailing_candidates();
            if candidates.is_empty() {
                return Ok(expr);
            }
            let pos0 = self.pos;
            let amb0 = self.ambiguities.len();
            let state = (expr, lhs_prec);
            match self.longest_match(&candidates, Some(&state), prec) {
                Ok(next) => {
                    expr = next.0;
                    lhs_prec = next.1;
                }
                // A failure that consumed nothing ends the loop (Lean's
                // `trailingLoop`: this is what makes application a fallback).
                Err(_) if self.pos == pos0 => {
                    self.ambiguities.truncate(amb0);
                    return Ok(state.0);
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// The trailing candidates at the current token.
    fn trailing_candidates(&mut self) -> Vec<Candidate> {
        let mut out = Vec::new();
        // Inside a tactic block `<;>` (lexed `<` `;` `>`) combines tactics: it ends the term.
        if self.tactic_args && self.at_then_combinator() {
            return out;
        }
        // Tokens that end a term (`)`, `,`, `then`, `:=`, `|` …) are not
        // special-cased: they start no argument because no leading form of
        // precedence `arg` or more is indexed by them, and no trailing form
        // either unless a notation declares one (Lean's `app` is
        // `many1 argArg`, decided by the tables).
        if self.app_arg_may_start() {
            out.push(Candidate::App);
        }
        if self.check(&TokenKind::Arrow) && !self.no_arrow {
            out.push(Candidate::Arrow);
        }
        if self.at_projection() {
            out.push(Candidate::Proj);
        }
        if self.ident_continues_dotted() {
            // The first part of a dotted identifier is no token.
            return out;
        }
        if let Some(key) = token_key(&self.current().kind) {
            for reg in self.env.trailing(key) {
                out.push(Candidate::Notation(reg));
            }
        }
        out
    }

    /// Whether an application argument may start here: whitespace before it
    /// (`checkWsBefore`), some leading form of precedence `arg` or more at
    /// the token (`termParser argPrec`), and the old guards of application
    /// (not at the start of a contextual declaration line or of the next
    /// instance method).
    fn app_arg_may_start(&mut self) -> bool {
        self.ws_before()
            && self.arg_column_ok()
            && !self.at_contextual_decl_line_start()
            && !self.at_lean_command_word_token()
            && !self.at_instance_method_start()
            && self.can_start_arg()
    }

    /// Whether the current token is a word with which a command of Lean starts (a keyword of
    /// Lean, see `lean_commands`), not the first part of a dotted identifier (`prefix.foo` is
    /// one identifier for Lean's tokenizer).
    fn at_lean_command_word_token(&self) -> bool {
        self.at_lean_command_keyword() && !self.ident_continues_dotted()
    }

    /// Whether a term of precedence `arg` can start at the current token:
    /// a builtin leading form or an active leading notation of precedence
    /// `arg` or more is indexed by it.
    fn can_start_arg(&mut self) -> bool {
        if self.builtin_leading_prec().is_some_and(|p| p >= prec::ARG) {
            return true;
        }
        if self.ident_continues_dotted() {
            return false;
        }
        token_key(&self.current().kind).is_some_and(|key| {
            self.env
                .leading(key)
                .iter()
                .any(|reg| reg.def.prec >= prec::ARG)
        })
    }

    /// Whether whitespace (or a comment) separates the current token from
    /// the previous one (Lean's `checkWsBefore`).
    pub(super) fn ws_before(&self) -> bool {
        if self.pos == 0 {
            return true;
        }
        match self.tokens.get(self.pos - 1) {
            Some(prev) => prev.span.end < self.current().span.start,
            None => true,
        }
    }

    /// `.f` / `.1` touching the term before it and the name after it.
    fn at_projection(&self) -> bool {
        if !self.check(&TokenKind::Dot) || self.pos == 0 {
            return false;
        }
        let dot = &self.current().span;
        let prev_touches = self
            .tokens
            .get(self.pos - 1)
            .is_some_and(|prev| prev.span.end == dot.start);
        let next = self.peek();
        prev_touches
            && next.span.start == dot.end
            && matches!(next.kind, TokenKind::Ident(_) | TokenKind::Nat(_))
    }

    /// Run every candidate from the current state and keep the best
    /// (see the module documentation). `lhs` is the left operand of a
    /// trailing position.
    fn longest_match(
        &mut self,
        candidates: &[Candidate],
        lhs: Option<&Parsed>,
        prec: u32,
    ) -> Result<Parsed, ParseError> {
        if let [only] = candidates {
            return self.run_candidate(only, lhs, prec);
        }
        let pos0 = self.pos;
        let offset0 = self.offset_here();
        let amb0 = self.ambiguities.len();
        let mut best: Option<(Outcome, u32, &Candidate)> = None;
        let mut tied: Vec<String> = Vec::new();
        for cand in candidates {
            self.pos = pos0;
            self.ambiguities.truncate(amb0);
            let result = self.run_candidate(cand, lhs, prec);
            let reach = match &result {
                Ok(_) => self.offset_here(),
                Err(e) => e.span.start.max(self.offset_here()),
            };
            let outcome = Outcome {
                result,
                pos: self.pos,
                ambiguities: self.ambiguities.split_off(amb0),
                reach,
            };
            let score = |o: &Outcome, p: u32| (o.reach, u8::from(o.result.is_ok()), p);
            let prio = cand.priority();
            match &best {
                None => best = Some((outcome, prio, cand)),
                Some((b, bp, _)) => {
                    let (new, old) = (score(&outcome, prio), score(b, *bp));
                    if new > old {
                        best = Some((outcome, prio, cand));
                        tied.clear();
                    } else if new == old && outcome.result.is_ok() {
                        tied.push(cand.name());
                    }
                }
            }
        }
        match best {
            Some((outcome, _, chosen)) => {
                self.pos = outcome.pos;
                self.ambiguities.extend(outcome.ambiguities);
                if !tied.is_empty() {
                    self.ambiguities.push(Ambiguity {
                        offset: offset0,
                        chosen: chosen.name(),
                        tied,
                    });
                }
                outcome.result
            }
            None => Err(self.fail_here("expression")),
        }
    }

    /// Run one candidate.
    fn run_candidate(
        &mut self,
        cand: &Candidate,
        lhs: Option<&Parsed>,
        prec: u32,
    ) -> Result<Parsed, ParseError> {
        match (cand, lhs) {
            (Candidate::Primary(p), _) => {
                if *p < prec {
                    return Err(self.precedence_error());
                }
                let saved = self.leading_prec;
                self.leading_prec = prec;
                let result = self.parse_primary();
                self.leading_prec = saved;
                Ok((result?, *p))
            }
            (Candidate::Notation(reg), None) => self.run_notation(&reg.def, None, prec),
            (Candidate::Notation(reg), Some(lhs)) => self.run_notation(&reg.def, Some(lhs), prec),
            (Candidate::App, Some(lhs)) => self.run_app(lhs, prec),
            (Candidate::Arrow, Some(lhs)) => self.run_arrow(lhs, prec),
            (Candidate::Proj, Some(lhs)) => self.run_proj(lhs),
            (_, None) => Err(self.fail_here("expression")),
        }
    }

    fn precedence_error(&self) -> ParseError {
        crate::error_impl::syntax_error(
            "unexpected token at this precedence level; consider parenthesizing the term",
            self.current().span.clone(),
        )
    }

    /// Application: `f a₁ … aₙ` (Lean's `app`, `trailing_parser:leadPrec:maxPrec many1 argArg`).
    fn run_app(&mut self, lhs: &Parsed, prec: u32) -> Result<Parsed, ParseError> {
        if prec::LEAD < prec || lhs.1 < prec::MAX {
            return Err(self.precedence_error());
        }
        let start = lhs.0.span.clone();
        let mut expr = lhs.0.clone();
        let mut count = 0usize;
        loop {
            if !self.app_arg_may_start() {
                break;
            }
            let pos0 = self.pos;
            let amb0 = self.ambiguities.len();
            match self.parse_app_arg() {
                Ok(arg) => {
                    let span = start.merge(&arg.span);
                    expr = Located::new(SurfaceExpr::App(Box::new(expr), Box::new(arg)), span);
                    count += 1;
                }
                Err(e) if self.pos == pos0 => {
                    self.pos = pos0;
                    self.ambiguities.truncate(amb0);
                    if count == 0 {
                        return Err(e);
                    }
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        if count == 0 {
            return Err(self.fail_here("argument"));
        }
        Ok((expr, prec::LEAD))
    }

    /// An application argument: a named argument `(x := e)` or a term at
    /// `arg` precedence.
    fn parse_app_arg(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        if self.check(&TokenKind::LParen) {
            if let TokenKind::Ident(_) = &self.peek().kind {
                if self.peek2().kind == TokenKind::Assign {
                    return self.parse_named_arg();
                }
            }
        }
        self.parse_expr_prec(prec::ARG)
    }

    /// Parse a named argument: `(x := expr)` (Lean: `withoutPosition` inside).
    fn parse_named_arg(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        self.without_position(|p| p.parse_named_arg_inner())
    }
    fn parse_named_arg_inner(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::LParen)?;
        let name = self.parse_ident()?;
        self.expect(TokenKind::Assign)?;
        let val = self.parse_expr()?;
        self.expect(TokenKind::RParen)?;
        let end = self.last_span();
        Ok(Located::new(
            SurfaceExpr::NamedArg(
                Box::new(Located::new(SurfaceExpr::Hole, start.clone())),
                name,
                Box::new(val),
            ),
            start.merge(&end),
        ))
    }

    /// The arrow `A → B` (Lean's `arrow`: `checkPrec 25`, right side at 25).
    fn run_arrow(&mut self, lhs: &Parsed, prec: u32) -> Result<Parsed, ParseError> {
        if prec::ARROW < prec {
            return Err(self.precedence_error());
        }
        self.advance();
        let rhs = self.parse_expr_prec(prec::ARROW)?;
        let span = lhs.0.span.merge(&rhs.span);
        let binder = Binder {
            name: "_".to_string(),
            ty: Some(Box::new(lhs.0.clone())),
            info: BinderKind::Default,
        };
        Ok((
            Located::new(SurfaceExpr::Pi(vec![binder], Box::new(rhs)), span),
            prec::MAX,
        ))
    }

    /// Projection `e.f` / `e.1`.
    fn run_proj(&mut self, lhs: &Parsed) -> Result<Parsed, ParseError> {
        self.advance();
        let field = match &self.current().kind {
            TokenKind::Ident(name) => name.clone(),
            // A field index (Lean's `fieldIdx`: a digit 1-9, then digits).
            // Any other number after the dot (`h.0`, `h.01`, `h.0x1`) is
            // the tokenizer's number, which Lean's projection rejects.
            TokenKind::Nat(n) if is_field_index(*n, &self.current().span) => n.to_string(),
            _ => return Err(self.fail_here("field name")),
        };
        let end = self.current().span.clone();
        self.advance();
        let span = lhs.0.span.merge(&end);
        Ok((
            Located::new(SurfaceExpr::Proj(Box::new(lhs.0.clone()), field), span),
            prec::MAX,
        ))
    }

    /// Consume an atom of a notation.
    fn expect_atom(
        &mut self,
        keys: &[String],
        text: &str,
    ) -> Result<crate::tokens::Span, ParseError> {
        let matches = token_key(&self.current().kind).is_some_and(|k| keys.iter().any(|x| x == k));
        if !matches {
            return Err(self.fail_here(text));
        }
        let span = self.current().span.clone();
        self.advance();
        Ok(span)
    }

    /// A notation: its items in order, with Lean's precedence checks.
    fn run_notation(
        &mut self,
        def: &Arc<NotationDef>,
        lhs: Option<&Parsed>,
        prec: u32,
    ) -> Result<Parsed, ParseError> {
        if def.prec < prec {
            return Err(self.precedence_error());
        }
        let mut items = def.items.iter();
        let mut args: Vec<Located<SurfaceExpr>> = Vec::new();
        let mut first_atom_span = None;
        let start = match lhs {
            Some((lhs_expr, lhs_prec)) => {
                if let Some(NotationItem::Term { prec: needed, .. }) = items.next() {
                    if lhs_prec < needed {
                        return Err(self.precedence_error());
                    }
                }
                args.push(lhs_expr.clone());
                lhs_expr.span.clone()
            }
            None => self.current().span.clone(),
        };
        let mut end = start.clone();
        for item in items {
            match item {
                NotationItem::Atom(atom) => {
                    let span = self.expect_atom(&atom.keys, atom.text())?;
                    if first_atom_span.is_none() {
                        first_atom_span = Some(span.clone());
                    }
                    end = span;
                }
                NotationItem::Term { prec: p, .. } => {
                    let arg = self.parse_expr_prec(*p)?;
                    end = arg.span.clone();
                    args.push(arg);
                }
            }
        }
        let span = start.merge(&end);
        let op_span = first_atom_span.unwrap_or_else(|| start.clone());
        let expr = notation_tree(def, args, span, op_span)?;
        Ok((expr, def.prec))
    }
}

/// The tree a notation produces from its arguments (see [`TreeShape`]): the legacy
/// `App(App(Var(head), a), b)` / `App(Var(head), a)` shapes, or a [`SurfaceExpr::Notation`]
/// node. `op_span` is the span of the notation's first atom (the head's span in a legacy tree).
pub(super) fn notation_tree(
    def: &Arc<NotationDef>,
    args: Vec<Located<SurfaceExpr>>,
    span: crate::tokens::Span,
    op_span: crate::tokens::Span,
) -> Result<Located<SurfaceExpr>, ParseError> {
    Ok(match (&def.shape, args.as_slice()) {
        (TreeShape::Legacy(head), [a]) => {
            let head = Located::new(SurfaceExpr::Var(head.clone()), op_span);
            Located::new(SurfaceExpr::App(Box::new(head), Box::new(a.clone())), span)
        }
        (TreeShape::Legacy(head), [a, b]) => {
            let head = Located::new(SurfaceExpr::Var(head.clone()), op_span);
            let app1 = Located::new(
                SurfaceExpr::App(Box::new(head), Box::new(a.clone())),
                span.clone(),
            );
            Located::new(SurfaceExpr::App(Box::new(app1), Box::new(b.clone())), span)
        }
        (TreeShape::Legacy(head), _) => {
            return Err(crate::error_impl::other_error(
                format!(
                    "the legacy-shaped notation `{head}` takes one or two arguments, not {}",
                    args.len()
                ),
                span,
            ))
        }
        (TreeShape::Notation, _) => Located::new(
            SurfaceExpr::Notation(Box::new(NotationApp {
                def: NotationRef(def.clone()),
                args,
            })),
            span,
        ),
    })
}

/// Whether a number token is spelled as a field index: positive, with
/// exactly the decimal digits of its value (no leading zero, base prefix or
/// `_`).
fn is_field_index(n: u64, span: &crate::tokens::Span) -> bool {
    n > 0 && span.end.saturating_sub(span.start) == n.to_string().len()
}
