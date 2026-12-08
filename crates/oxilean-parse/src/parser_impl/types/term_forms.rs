//! Block terms: `match`, `fun` (with binders, pattern binders or
//! alternatives), destructuring `let` / `have`, `do` blocks, nested actions
//! and `calc` chains.
//!
//! OxiLean's surface syntax is layout-free, so every place where Lean 4
//! decides by indentation where something ends has an explicit delimiter:
//!
//! | form | OxiLean | ends at |
//! |------|---------|---------|
//! | lambda | `fun x (y : T) -> e`, `fun x => e` | end of the body |
//! | pattern lambda | `fun ⟨a, b⟩ c -> e`, `fun (a, b) -> e` | end of the body |
//! | alternatives lambda | `fun \| p₁, p₂ -> a \| q₁, q₂ -> b` | the last right-hand side |
//! | match | `match (motive := T) h : e₁, e₂ with \| p₁, p₂ -> a \| …` | the last right-hand side |
//! | destructuring let | `let ⟨a, b⟩ : T := v in body` | end of the body |
//! | destructuring have | `have ⟨a, b⟩ : T := v; body` | end of the body |
//! | do block | `do { i₁; i₂; e }` or `do i₁; i₂; e` | `}`, or the last item without a `;` after it |
//! | nested action | `(← e)` / `(<- e)` | `)` |
//! | calc | `calc a = b := p₁; _ = c := p₂` or `calc a; _ = b := p` | the last step without a `;` after it |
//!
//! Grammar decisions:
//!
//! - The arrow of a lambda and of an alternative is `->` or `=>` (the
//!   pretty-printer writes `=>`; `->` is OxiLean's own arrow). `=>` occurs
//!   nowhere else in a term, so accepting both is unambiguous.
//! - Alternatives run as far as they can: a right-hand side ends at the next
//!   `|` (a stop token of every term), and a `match` / `fun | …` nested in a
//!   right-hand side takes all following alternatives, as in Lean. A match
//!   inside a larger term is therefore written in brackets, as Lean requires
//!   too.
//! - Inside one alternative, `|` before the arrow separates pattern rows that
//!   share the right-hand side (`| a | b -> e`). Each row has one pattern per
//!   scrutinee (per argument for `fun | …`), separated by `,`.
//! - A single-scrutinee match without a name and a motive is a
//!   `SurfaceExpr::Match` (several rows become one `Pattern::Or`); every
//!   other match is a `SurfaceExpr::MultiMatch`. Guards (`| p if g -> e`)
//!   exist only in the single-scrutinee form.
//! - A `fun` whose binders include a pattern (`⟨…⟩`, or `(…)` whose first
//!   top-level separator is `,`) is a pattern lambda: every binder is read as
//!   a pattern, and the lambda is `SurfaceExpr::LamAlts` with one
//!   alternative — Lean's own reading (`fun x y => match x, y with | …`).
//!   Implicit, instance and typed binders cannot be mixed with patterns.
//! - Patterns: `_`, literals, variables, constructor applications `C p …`
//!   (also with a bracketed head, `(C) p …`, as Lean reads patterns as
//!   terms), leading-dot constructors `.c p …`, `(p)`, tuples `(p, q, …)`,
//!   anonymous constructors `⟨p, q, …⟩`, alternatives `(p | q)` inside
//!   brackets, type ascriptions `(p : T)` (also as lambda binders,
//!   `fun (⟨x, hx⟩ : T) => e`), cons `p :: q` (the constructor `List.cons`) and `p + n` with
//!   a numeral `n` (the constructor `+`, as the operator is named in terms).
//! - `do` items are separated by `;`, Lean's own separator; an unbraced block
//!   takes every following `;`-separated item. Items: `let x [: T] := e`,
//!   `let x [: T] ← e`, `let ⟨…⟩ [: T] := e`, `let ⟨…⟩ [: T] ← e`,
//!   `x ← e`, `return e` and a bare term.
//! - `calc` steps are separated by `;`. After a `;` the chain continues only
//!   when the text up to the next `;` or closing bracket holds a `:=` of its
//!   own (and does not start a `let` / `have`, whose `:=` would be theirs),
//!   so a `calc` that is the value of a `have` still hands the `;` before the
//!   body back. A step is a relation `a R b := proof`; `R` is an operator or
//!   a name, `_` stays a hole, and the first line may be a bare term.
//!
//! Nothing here skips a token: a form either parses completely or returns an
//! error.

use super::*;
use crate::error_impl::{binder_error, pattern_error, syntax_error};
use crate::tokens::Span;

/// An alternative as read, before it is lowered to a `MatchArm` or kept as a
/// [`MatchAlt`].
struct RawAlt {
    rows: Vec<Vec<Located<Pattern>>>,
    guard: Option<Located<SurfaceExpr>>,
    rhs: Located<SurfaceExpr>,
}

/// Infix symbol of a relation or operator that the parser represents as a
/// binary application of the name `name` (see `get_binop_name`).
fn infix_symbol(name: &str) -> Option<&'static str> {
    Some(match name {
        "Eq" => "=",
        "Ne" => "\u{2260}",
        "Lt" => "<",
        "Le" => "\u{2264}",
        "Gt" => ">",
        "Ge" => "\u{2265}",
        "Iff" => "\u{2194}",
        "And" => "\u{2227}",
        "Or" => "\u{2228}",
        "+" => "+",
        "-" => "-",
        "*" => "*",
        "/" => "/",
        "%" => "%",
        "^" => "^",
        "&&" => "&&",
        "||" => "||",
        _ => return None,
    })
}

impl Parser {
    /// Token `offset` places after the current one (the last token, `Eof`,
    /// past the end).
    fn token_ahead(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos + offset)
            .unwrap_or(&self.tokens[self.tokens.len() - 1])
    }
    /// Span of the most recently consumed token (the end of a construct that was just
    /// closed: `)`, `]`, `⟩`, `}`, the last identifier of a path).
    pub(super) fn last_span(&self) -> Span {
        match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.clone(),
            None => self.current().span.clone(),
        }
    }
    /// Whether the current token is the arrow of a lambda or alternative.
    fn at_alt_arrow(&self) -> bool {
        matches!(self.current().kind, TokenKind::Arrow | TokenKind::FatArrow)
    }
    /// Consume the arrow of a lambda or alternative (`->` or `=>`).
    fn expect_alt_arrow(&mut self) -> Result<(), ParseError> {
        if self.at_alt_arrow() {
            self.advance();
            Ok(())
        } else {
            Err(ParseError::unexpected(
                vec!["->".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ))
        }
    }
    /// Whether the current token starts a `.name` (a dot touching a name).
    fn at_dot_name(&self) -> bool {
        self.check(&TokenKind::Dot)
            && matches!(self.peek().kind, TokenKind::Ident(_))
            && self.current().span.end == self.peek().span.start
    }
    /// Read a name whose first component is the current identifier,
    /// together with the `.component`s that touch it (`Foo.bar.baz`; the
    /// lexer splits such names at the dots).
    pub(super) fn parse_dotted_name(&mut self) -> Result<String, ParseError> {
        let mut name = self.parse_ident()?;
        while self.at_dot_name() && self.last_span().end == self.current().span.start {
            self.advance();
            name.push('.');
            name.push_str(&self.parse_ident()?);
        }
        Ok(name)
    }
    /// The number of tokens that spell `::` at token index `i`: 1 for the
    /// token `::` (a token while the core notation `List.cons` is active), 2
    /// for two touching colons, 0 otherwise.
    pub(super) fn cons_width_at(&self, i: usize) -> usize {
        let tok = self.token_at(i);
        match &tok.kind {
            TokenKind::Symbol(s) if s == "::" => 1,
            TokenKind::Colon
                if self.token_at(i + 1).kind == TokenKind::Colon
                    && tok.span.end == self.token_at(i + 1).span.start =>
            {
                2
            }
            _ => 0,
        }
    }
    /// Whether the current tokens spell `::`.
    fn at_cons(&self) -> bool {
        self.cons_width_at(self.pos) > 0
    }
    /// Consume the `::` at the current position.
    pub(super) fn expect_cons(&mut self) -> Result<(), ParseError> {
        match self.cons_width_at(self.pos) {
            0 => Err(ParseError::unexpected(
                vec!["::".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            )),
            width => {
                self.pos += width;
                Ok(())
            }
        }
    }

    // ------------------------------------------------------------ lambda

    /// Parse a lambda: `fun binders -> body`, a pattern lambda
    /// `fun ⟨a, b⟩ c -> body`, or alternatives `fun | p -> a | q -> b`.
    pub(super) fn parse_lambda(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Fun)?;
        if self.check(&TokenKind::Bar) {
            let alts = self.parse_alternatives(false)?;
            let end = self.last_span();
            let alts = Self::keep_alternatives(alts, &start)?;
            return Ok(Located::new(SurfaceExpr::LamAlts(alts), start.merge(&end)));
        }
        if self.fun_binders_have_pattern() {
            let mut row = Vec::new();
            while !self.at_alt_arrow() {
                row.push(self.parse_fun_pattern_binder()?);
            }
            self.expect_alt_arrow()?;
            let body = self.parse_expr()?;
            let span = start.merge(&body.span);
            let alt = MatchAlt {
                rows: vec![row],
                rhs: body,
            };
            return Ok(Located::new(SurfaceExpr::LamAlts(vec![alt]), span));
        }
        let binders = self.parse_binders_opt_type()?;
        self.expect_alt_arrow()?;
        let body = self.parse_expr()?;
        let end = body.span.clone();
        Ok(Located::new(
            SurfaceExpr::Lam(binders, Box::new(body)),
            start.merge(&end),
        ))
    }
    /// The alternatives `| p => e …` at the current `|` as a pattern-matching `fun` (the right
    /// side of an instance field defined by alternatives); `start` begins the span.
    pub(super) fn parse_alternatives_fun(
        &mut self,
        start: &Span,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let alts = self.parse_alternatives(false)?;
        let end = self.last_span();
        let alts = Self::keep_alternatives(alts, start)?;
        Ok(Located::new(SurfaceExpr::LamAlts(alts), start.merge(&end)))
    }
    /// Look ahead over the binders of a `fun`: whether one of them is a
    /// pattern (`⟨…⟩`, or `(…)` whose first top-level separator is a comma
    /// or which opens with another bracket).
    fn fun_binders_have_pattern(&self) -> bool {
        let mut i = 0;
        loop {
            match &self.token_ahead(i).kind {
                TokenKind::LAngle => return true,
                TokenKind::LParen => {
                    if matches!(
                        self.token_ahead(i + 1).kind,
                        TokenKind::LParen | TokenKind::LAngle
                    ) {
                        return true;
                    }
                    match self.paren_group_shape(i) {
                        (true, _) => return true,
                        (false, Some(close)) => i = close + 1,
                        (false, None) => return false,
                    }
                }
                TokenKind::LBrace | TokenKind::LBracket => match self.group_end(i) {
                    Some(close) => i = close + 1,
                    None => return false,
                },
                TokenKind::Ident(_) | TokenKind::Underscore => i += 1,
                _ => return false,
            }
        }
    }
    /// For the bracket group opening at `offset`: whether a comma comes
    /// before any colon at its top level, and the offset of its closer.
    fn paren_group_shape(&self, offset: usize) -> (bool, Option<usize>) {
        let mut depth = 0usize;
        let mut i = offset;
        let mut decided = None;
        loop {
            match &self.token_ahead(i).kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket | TokenKind::LAngle => {
                    depth += 1
                }
                TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket | TokenKind::RAngle => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return (decided.unwrap_or(false), Some(i));
                    }
                }
                TokenKind::Comma if depth == 1 && decided.is_none() => decided = Some(true),
                TokenKind::Colon if depth == 1 && decided.is_none() => decided = Some(false),
                TokenKind::Eof => return (false, None),
                _ => {}
            }
            i += 1;
        }
    }
    /// Offset of the closer of the bracket group opening at `offset`.
    fn group_end(&self, offset: usize) -> Option<usize> {
        self.paren_group_shape(offset).1
    }
    /// One binder of a pattern lambda, read as a pattern.
    fn parse_fun_pattern_binder(&mut self) -> Result<Located<Pattern>, ParseError> {
        match &self.current().kind {
            TokenKind::LBrace | TokenKind::LBracket => Err(binder_error(
                "an implicit or instance binder cannot be mixed with pattern binders",
                self.current().span.clone(),
            )),
            TokenKind::Ident(_) | TokenKind::Underscore | TokenKind::LParen | TokenKind::LAngle => {
                self.parse_atomic_pattern()
            }
            _ => Err(ParseError::unexpected(
                vec!["pattern".to_string(), "->".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            )),
        }
    }

    // ------------------------------------------------------------- match

    /// Parse `match (motive := T) h : e₁, e₂ with | p₁, p₂ -> a | …`.
    pub(super) fn parse_match(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Match)?;
        let motive = if self.check(&TokenKind::LParen)
            && matches!(&self.peek().kind, TokenKind::Ident(n) if n == "motive")
            && self.peek2().kind == TokenKind::Assign
        {
            self.advance();
            self.advance();
            self.advance();
            let motive = self.parse_expr()?;
            self.expect(TokenKind::RParen)?;
            Some(motive)
        } else {
            None
        };
        let mut scrutinees = vec![self.parse_scrutinee()?];
        while self.consume(TokenKind::Comma) {
            scrutinees.push(self.parse_scrutinee()?);
        }
        self.expect(TokenKind::With)?;
        let simple = motive.is_none() && scrutinees.len() == 1 && scrutinees[0].name.is_none();
        let alts = self.parse_alternatives(simple)?;
        let span = start.merge(&self.last_span());
        for alt in &alts {
            if alt.rows.iter().any(|row| row.len() != scrutinees.len()) {
                return Err(pattern_error(
                    format!(
                        "an alternative of this match needs {} pattern(s), one per scrutinee",
                        scrutinees.len()
                    ),
                    alt.rhs.span.clone(),
                ));
            }
        }
        if simple {
            let scrutinee = scrutinees.remove(0).expr;
            let arms = alts.into_iter().map(Self::lower_to_arm).collect();
            return Ok(Located::new(
                SurfaceExpr::Match(Box::new(scrutinee), arms),
                span,
            ));
        }
        let alts = Self::keep_alternatives(alts, &start)?;
        Ok(Located::new(
            SurfaceExpr::MultiMatch(Box::new(MultiMatch {
                motive,
                scrutinees,
                alts,
            })),
            span,
        ))
    }
    /// One scrutinee: `e` or `h : e`.
    fn parse_scrutinee(&mut self) -> Result<MatchScrutinee, ParseError> {
        let name = match &self.current().kind {
            TokenKind::Ident(n) if self.peek().kind == TokenKind::Colon && !self.peek_is_cons() => {
                let n = n.clone();
                self.advance();
                self.advance();
                Some(n)
            }
            _ => None,
        };
        let expr = self.parse_expr()?;
        Ok(MatchScrutinee { name, expr })
    }
    /// Whether the token after the current one starts `::`.
    fn peek_is_cons(&self) -> bool {
        self.cons_width_at(self.pos + 1) > 0
    }
    /// Parse alternatives `| row (| row)* [if guard] -> rhs` until no `|`
    /// follows a right-hand side. The first `|` is optional.
    fn parse_alternatives(&mut self, guards: bool) -> Result<Vec<RawAlt>, ParseError> {
        let mut alts = Vec::new();
        self.consume(TokenKind::Bar);
        loop {
            let mut rows = vec![self.parse_pattern_row()?];
            while self.consume(TokenKind::Bar) {
                rows.push(self.parse_pattern_row()?);
            }
            let guard = if guards && self.check(&TokenKind::If) {
                self.advance();
                let saved = std::mem::replace(&mut self.no_arrow, true);
                let guard = self.parse_expr();
                self.no_arrow = saved;
                Some(guard?)
            } else {
                None
            };
            self.expect_alt_arrow()?;
            let rhs = self.parse_expr()?;
            alts.push(RawAlt { rows, guard, rhs });
            if !self.consume(TokenKind::Bar) {
                break;
            }
        }
        Ok(alts)
    }
    /// One pattern row: `p₁, p₂, …`.
    fn parse_pattern_row(&mut self) -> Result<Vec<Located<Pattern>>, ParseError> {
        let mut row = vec![self.parse_pattern()?];
        while self.consume(TokenKind::Comma) {
            row.push(self.parse_pattern()?);
        }
        Ok(row)
    }
    /// A single-column alternative as a `MatchArm` (rows become `Pattern::Or`).
    fn lower_to_arm(alt: RawAlt) -> MatchArm {
        let mut patterns = alt.rows.into_iter().flatten();
        let first = patterns.next();
        let pattern = patterns.fold(first, |acc, next| {
            acc.map(|left| {
                let span = left.span.merge(&next.span);
                Located::new(Pattern::Or(Box::new(left), Box::new(next)), span)
            })
        });
        MatchArm {
            pattern: pattern.unwrap_or_else(|| Located::new(Pattern::Wild, alt.rhs.span.clone())),
            guard: alt.guard,
            rhs: alt.rhs,
        }
    }
    /// Alternatives kept as [`MatchAlt`]s: every row of every alternative
    /// must have the same length, and no alternative may have a guard.
    fn keep_alternatives(alts: Vec<RawAlt>, start: &Span) -> Result<Vec<MatchAlt>, ParseError> {
        let arity = alts
            .first()
            .and_then(|a| a.rows.first())
            .map_or(0, Vec::len);
        let mut out = Vec::with_capacity(alts.len());
        for alt in alts {
            if alt.guard.is_some() {
                return Err(syntax_error(
                    "a guard is only allowed in a match with one unnamed scrutinee",
                    start.clone(),
                ));
            }
            if alt.rows.iter().any(|row| row.len() != arity) {
                return Err(pattern_error(
                    format!("every alternative needs {arity} pattern(s)"),
                    alt.rhs.span.clone(),
                ));
            }
            out.push(MatchAlt {
                rows: alt.rows,
                rhs: alt.rhs,
            });
        }
        Ok(out)
    }

    // ---------------------------------------------------------- patterns

    /// Parse a pattern: an application pattern, followed by `:: pattern` or
    /// `+ n`.
    pub(super) fn parse_pattern(&mut self) -> Result<Located<Pattern>, ParseError> {
        let head = self.parse_app_pattern()?;
        if self.at_cons() {
            self.expect_cons()?;
            let tail = self.parse_pattern()?;
            let span = head.span.merge(&tail.span);
            return Ok(Located::new(
                Pattern::Ctor("List.cons".to_string(), vec![head, tail]),
                span,
            ));
        }
        if self.check(&TokenKind::Plus) {
            if let TokenKind::Nat(n) = self.peek().kind {
                self.advance();
                let lit_span = self.current().span.clone();
                self.advance();
                let span = head.span.merge(&lit_span);
                let lit = Located::new(Pattern::Lit(Literal::Nat(n)), lit_span);
                return Ok(Located::new(
                    Pattern::Ctor("+".to_string(), vec![head, lit]),
                    span,
                ));
            }
        }
        Ok(head)
    }
    /// A constructor (or `.ctor`) applied to atomic patterns, or an atomic
    /// pattern.
    fn parse_app_pattern(&mut self) -> Result<Located<Pattern>, ParseError> {
        let start = self.current().span.clone();
        let name = if let TokenKind::Ident(_) = &self.current().kind {
            self.parse_dotted_name()?
        } else if self.at_dot_name() {
            self.advance();
            format!(".{}", self.parse_ident()?)
        } else if self.check(&TokenKind::LParen) {
            // A bracketed head applied to arguments, `(Sum.inl) a`: Lean
            // reads patterns as terms, so this is the application `Sum.inl a`.
            let head = self.parse_atomic_pattern()?;
            match head.value {
                Pattern::Var(name) if self.can_start_pattern() => name,
                Pattern::Ctor(name, args) if args.is_empty() && self.can_start_pattern() => name,
                _ => return Ok(head),
            }
        } else {
            return self.parse_atomic_pattern();
        };
        let mut args = Vec::new();
        while self.can_start_pattern() {
            args.push(self.parse_atomic_pattern()?);
        }
        let span = start.merge(&self.last_span());
        Ok(Located::new(Self::name_pattern(name, args), span))
    }
    /// A name applied to argument patterns. A bare atomic name is a pattern
    /// variable; a dotted (`Nat.zero`) or leading-dot (`.zero`) name names a
    /// constant even without arguments, as a pattern variable is atomic.
    fn name_pattern(name: String, args: Vec<Located<Pattern>>) -> Pattern {
        if args.is_empty() && !name.contains('.') {
            Pattern::Var(name)
        } else {
            Pattern::Ctor(name, args)
        }
    }
    /// Parse an atomic pattern (an argument of a constructor pattern, or a
    /// binder of a pattern lambda).
    pub(super) fn parse_atomic_pattern(&mut self) -> Result<Located<Pattern>, ParseError> {
        let start = self.current().span.clone();
        match &self.current().kind.clone() {
            TokenKind::Underscore => {
                self.advance();
                Ok(Located::new(Pattern::Wild, start))
            }
            TokenKind::Nat(n) => {
                let n = *n;
                self.advance();
                Ok(Located::new(Pattern::Lit(Literal::Nat(n)), start))
            }
            TokenKind::String(s) => {
                let s = s.clone();
                self.advance();
                Ok(Located::new(Pattern::Lit(Literal::String(s)), start))
            }
            TokenKind::Ident(_) => {
                let name = self.parse_dotted_name()?;
                Ok(Located::new(
                    Self::name_pattern(name, Vec::new()),
                    start.merge(&self.last_span()),
                ))
            }
            TokenKind::Dot if self.at_dot_name() => {
                self.advance();
                let name = format!(".{}", self.parse_ident()?);
                Ok(Located::new(
                    Pattern::Ctor(name, vec![]),
                    start.merge(&self.last_span()),
                ))
            }
            TokenKind::LParen => {
                self.advance();
                if self.consume(TokenKind::RParen) {
                    return Ok(Located::new(
                        Pattern::Tuple(vec![]),
                        start.merge(&self.last_span()),
                    ));
                }
                let first = self.parse_or_pattern()?;
                if self.consume(TokenKind::Colon) {
                    let ty = self.parse_expr()?;
                    self.expect(TokenKind::RParen)?;
                    return Ok(Located::new(
                        Pattern::Typed(Box::new(first), Box::new(ty)),
                        start.merge(&self.last_span()),
                    ));
                }
                if self.check(&TokenKind::Comma) {
                    let mut elems = vec![first];
                    while self.consume(TokenKind::Comma) {
                        elems.push(self.parse_or_pattern()?);
                    }
                    self.expect(TokenKind::RParen)?;
                    return Ok(Located::new(
                        Pattern::Tuple(elems),
                        start.merge(&self.last_span()),
                    ));
                }
                self.expect(TokenKind::RParen)?;
                Ok(first)
            }
            TokenKind::LAngle => {
                self.advance();
                let mut elems = Vec::new();
                if !self.check(&TokenKind::RAngle) {
                    elems.push(self.parse_or_pattern()?);
                    while self.consume(TokenKind::Comma) {
                        elems.push(self.parse_or_pattern()?);
                    }
                }
                self.expect(TokenKind::RAngle)?;
                Ok(Located::new(
                    Pattern::AnonCtor(elems),
                    start.merge(&self.last_span()),
                ))
            }
            _ => Err(ParseError::unexpected(
                vec!["pattern".to_string()],
                self.current().kind.clone(),
                start,
            )),
        }
    }
    /// A pattern inside brackets, where `p | q` is an or-pattern.
    fn parse_or_pattern(&mut self) -> Result<Located<Pattern>, ParseError> {
        let mut pat = self.parse_pattern()?;
        while self.consume(TokenKind::Bar) {
            let right = self.parse_pattern()?;
            let span = pat.span.merge(&right.span);
            pat = Located::new(Pattern::Or(Box::new(pat), Box::new(right)), span);
        }
        Ok(pat)
    }
    /// Check if the current token can start an atomic pattern.
    pub(super) fn can_start_pattern(&self) -> bool {
        matches!(
            self.current().kind,
            TokenKind::Ident(_)
                | TokenKind::Nat(_)
                | TokenKind::String(_)
                | TokenKind::Underscore
                | TokenKind::LParen
                | TokenKind::LAngle
        ) || self.at_dot_name()
    }

    // -------------------------------------------------------- let / have

    /// Parse `let x [: T] := v; body` (also `in` before the body, and the body on the next
    /// line) or `let ⟨a, b⟩ [: T] := v; body`.
    ///
    /// Lean: `withPosition("let " letDecl) optSemicolon term` (`Lean/Parser/Term.lean`): the
    /// application arguments of the declaration are `checkColGt` against the column of `let`,
    /// so a line that starts in that column (or before it) is the body.
    pub(super) fn parse_let(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Let)?;
        if matches!(self.current().kind, TokenKind::LParen | TokenKind::LAngle) {
            return self.parse_pattern_binding(LocalKeyword::Let, start);
        }
        let (name, ty, val) = self.with_local_position(&start, |p| {
            let name = p.parse_ident()?;
            let ty = if p.consume(TokenKind::Colon) {
                Some(Box::new(p.parse_expr()?))
            } else {
                None
            };
            p.expect(TokenKind::Assign)?;
            let val = p.parse_expr()?;
            Ok((name, ty, val))
        })?;
        self.local_body_separator(LocalKeyword::Let)?;
        let body = self.parse_expr()?;
        let end = body.span.clone();
        Ok(Located::new(
            SurfaceExpr::Let(name, ty, Box::new(val), Box::new(body)),
            start.merge(&end),
        ))
    }
    /// Parse `have h : T := proof; body`, `have : T := proof` (the hypothesis is `this`),
    /// `have h := proof` (the type is a hole), with the body after `;` or on the next line, or
    /// `have ⟨a, b⟩ [: T] := v; body`.
    ///
    /// Lean: `withPosition("have" haveDecl) optSemicolon term`, laid out as `let` is.
    pub(super) fn parse_have(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Have)?;
        if matches!(self.current().kind, TokenKind::LParen | TokenKind::LAngle) {
            return self.parse_pattern_binding(LocalKeyword::Have, start);
        }
        let (name, ty, proof) = self.with_local_position(&start, |p| {
            let name = match p.current().kind {
                TokenKind::Colon | TokenKind::Assign => "this".to_string(),
                TokenKind::Underscore => {
                    p.advance();
                    "_".to_string()
                }
                _ => p.parse_ident()?,
            };
            let ty = if p.consume(TokenKind::Colon) {
                p.parse_expr()?
            } else {
                Located::new(SurfaceExpr::Hole, p.current().span.clone())
            };
            p.expect(TokenKind::Assign)?;
            let proof = p.parse_expr()?;
            Ok((name, ty, proof))
        })?;
        self.local_body_separator(LocalKeyword::Have)?;
        let body = self.parse_expr()?;
        let end = body.span.clone();
        Ok(Located::new(
            SurfaceExpr::Have(name, Box::new(ty), Box::new(proof), Box::new(body)),
            start.merge(&end),
        ))
    }
    /// Runs `body` with the position of a local declaration (`have`, `let`, `suffices`) saved at
    /// its keyword, Lean's `withPosition`: an application argument must start in a column past
    /// it (`checkColGt` of `argument`).
    pub(super) fn with_local_position<R>(
        &mut self,
        keyword: &Span,
        body: impl FnOnce(&mut Self) -> Result<R, ParseError>,
    ) -> Result<R, ParseError> {
        let layout = LayoutState {
            position: Some(keyword.column),
            arg_col_gt: true,
            ..self.layout()
        };
        self.with_layout(layout, body)
    }
    /// Lean's `optSemicolon` before the body of a local declaration: `";" <|>
    /// checkLinebreakBefore` (real Lean: "expected ';' or line break",
    /// `tui-r3-parse-work/p4/a_same_line.lean`). OxiLean also reads `in` after `let`.
    pub(super) fn local_body_separator(&mut self, keyword: LocalKeyword) -> Result<(), ParseError> {
        if self.consume(TokenKind::Semicolon) {
            return Ok(());
        }
        if keyword == LocalKeyword::Let && self.consume(TokenKind::In) {
            return Ok(());
        }
        if self.linebreak_before() && !self.is_eof() {
            return Ok(());
        }
        Err(crate::error_impl::other_error(
            "expected ';' or line break".to_string(),
            self.current().span.clone(),
        ))
    }
    /// The rest of a destructuring `let` or `have` (the body after `;`, `in` for `let`, or a
    /// line break), from its pattern on.
    fn parse_pattern_binding(
        &mut self,
        keyword: LocalKeyword,
        start: Span,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let (pattern, ty, val) = self.with_local_position(&start, |p| {
            let pattern = p.parse_atomic_pattern()?;
            let ty = if p.consume(TokenKind::Colon) {
                Some(p.parse_expr()?)
            } else {
                None
            };
            p.expect(TokenKind::Assign)?;
            let val = p.parse_expr()?;
            Ok((pattern, ty, val))
        })?;
        self.local_body_separator(keyword)?;
        let body = self.parse_expr()?;
        let span = start.merge(&body.span);
        Ok(Located::new(
            SurfaceExpr::LetPattern(Box::new(PatternLet {
                keyword,
                pattern,
                ty,
                val,
                body,
            })),
            span,
        ))
    }

    // -------------------------------------------------------------- do

    /// Parse one item of a do block (an element OxiLean reads into a term).
    pub(super) fn parse_do_action(&mut self) -> Result<DoAction, ParseError> {
        if self.consume(TokenKind::Let) {
            if let TokenKind::Ident(_) = &self.current().kind {
                let name = self.parse_ident()?;
                if self.consume(TokenKind::Colon) {
                    let ty = self.parse_expr()?;
                    return if self.consume(TokenKind::Assign) {
                        Ok(DoAction::LetTyped(name, ty, self.parse_expr()?))
                    } else {
                        self.expect_do_arrow()?;
                        Ok(DoAction::BindTyped(name, ty, self.parse_expr()?))
                    };
                }
                return if self.consume(TokenKind::Assign) {
                    Ok(DoAction::Let(name, self.parse_expr()?))
                } else {
                    self.expect_do_arrow()?;
                    Ok(DoAction::Bind(name, self.parse_expr()?))
                };
            }
            let pattern = self.parse_atomic_pattern()?;
            let ty = if self.consume(TokenKind::Colon) {
                Some(self.parse_expr()?)
            } else {
                None
            };
            return if self.consume(TokenKind::Assign) {
                Ok(DoAction::LetPattern(pattern, ty, self.parse_expr()?))
            } else {
                self.expect_do_arrow()?;
                Ok(DoAction::BindPattern(pattern, ty, self.parse_expr()?))
            };
        }
        if self.consume(TokenKind::Return) {
            return Ok(DoAction::Return(self.parse_expr()?));
        }
        if let TokenKind::Ident(_) = &self.current().kind {
            if self.peek().kind == TokenKind::LeftArrow {
                let name = self.parse_ident()?;
                self.expect(TokenKind::LeftArrow)?;
                let val = self.parse_expr()?;
                return Ok(DoAction::Bind(name, val));
            }
        }
        let expr = self.parse_expr()?;
        Ok(DoAction::Expr(expr))
    }
    /// The `:=` / `←` after the binder of a do-`let`: only `←` is left here.
    fn expect_do_arrow(&mut self) -> Result<(), ParseError> {
        if self.consume(TokenKind::LeftArrow) {
            Ok(())
        } else {
            Err(ParseError::unexpected(
                vec![":=".to_string(), "<-".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ))
        }
    }
    /// Parse a nested action `(← e)`; the current token is the `(`.
    pub(super) fn parse_nested_action(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::LParen)?;
        self.expect(TokenKind::LeftArrow)?;
        let action = self.parse_expr()?;
        self.expect(TokenKind::RParen)?;
        Ok(Located::new(
            SurfaceExpr::NestedAction(Box::new(action)),
            start.merge(&self.last_span()),
        ))
    }

    // ------------------------------------------------------------- calc

    /// Parse a calc chain: `calc a R b := p; _ R c := q; …` or
    /// `calc a; _ R b := p; …`.
    pub(super) fn parse_calc(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        if !self.check_ident("calc") {
            return Err(ParseError::unexpected(
                vec!["calc".to_string()],
                self.current().kind.clone(),
                start,
            ));
        }
        self.advance();
        // `withPosition(calcFirstStep)`: the arguments of the first step's terms start right
        // of its first column.
        let first_layout = self.calc_step_layout(self.current().span.column);
        let (first, first_proof) = self.with_layout(first_layout, |p| {
            let first = p.parse_expr()?;
            let proof = if p.consume(TokenKind::Assign) {
                Some(p.parse_expr()?)
            } else {
                None
            };
            Ok::<_, ParseError>((first, proof))
        })?;
        let mut steps = Vec::new();
        let head = match first_proof {
            Some(proof) => {
                steps.push(Self::calc_step(first, proof)?);
                None
            }
            None => Some(first),
        };
        // Lean's `calcSteps`: `withPosition(calcFirstStep) withPosition((calcStep ppLine)*)`,
        // each step `colGe term " := " term`. A step on a line of its own, at or right of the
        // column of the first of the following steps, continues the chain; so does a step
        // after `;`.
        let mut steps_column: Option<usize> = None;
        loop {
            if self.check(&TokenKind::Semicolon) && self.calc_step_follows_at(1) {
                self.advance();
            } else if self.calc_newline_step_follows(steps_column) {
                steps_column.get_or_insert(self.current().span.column);
            } else {
                break;
            }
            let layout = match steps_column {
                Some(col) => self.calc_step_layout(col),
                None => self.layout(),
            };
            let (term, proof) = self.with_layout(layout, |p| {
                let term = p.parse_expr()?;
                p.expect(TokenKind::Assign)?;
                Ok::<_, ParseError>((term, p.parse_expr()?))
            })?;
            steps.push(Self::calc_step(term, proof)?);
        }
        let span = start.merge(&self.last_span());
        match head {
            None => Ok(Located::new(SurfaceExpr::Calc(steps), span)),
            Some(head) if !steps.is_empty() => Ok(Located::new(
                SurfaceExpr::CalcFrom(Box::new(head), steps),
                span,
            )),
            Some(_) => Err(ParseError::unexpected(
                vec![":=".to_string(), ";".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            )),
        }
    }
    /// At the identifier `calc`: whether a chain follows (the next token
    /// starts a term), so that `calc` is an ordinary name elsewhere.
    pub(super) fn calc_chain_follows(&mut self) -> bool {
        self.advance();
        let follows = self.can_start_expr() && !self.is_stop_token();
        self.pos -= 1;
        follows
    }
    /// Inside a calc chain: whether a step starts `first` tokens ahead (after a `;`: 1; at
    /// the current token: 0), i.e. the tokens up to the next `;` / closing bracket / command
    /// hold a `:=` at their top level that no `let` / `have` of theirs claims.
    fn calc_step_follows_at(&self, first: usize) -> bool {
        let mut depth = 0usize;
        let mut i = first;
        loop {
            if i > first && self.is_decl_start_at(self.pos + i) {
                return false;
            }
            match &self.token_ahead(i).kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket | TokenKind::LAngle => {
                    depth += 1
                }
                TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket | TokenKind::RAngle => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                TokenKind::Assign if depth == 0 => return true,
                TokenKind::Semicolon | TokenKind::Let | TokenKind::Have if depth == 0 => {
                    return false
                }
                // A nested `calc` owns the `:=` of its own steps.
                TokenKind::Ident(name) if depth == 0 && name == "calc" => return false,
                TokenKind::Eof => return false,
                _ => {}
            }
            i += 1;
        }
    }
    /// After a calc step: whether the current token starts a further step on a line of its
    /// own (Lean's `colGe` against `column`, the column of the first such step, when one was
    /// read already): it is the first token of its line, not a command, and a `:=` of the
    /// step follows at the top level.
    fn calc_newline_step_follows(&mut self, column: Option<usize>) -> bool {
        let starts_line = match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.line < self.current().span.line,
            None => false,
        };
        starts_line
            && column.is_none_or(|c| self.current().span.column >= c)
            && self.position.is_none_or(|p| self.current().span.column > p)
            && !self.is_decl_start_at(self.pos)
            && self.can_start_expr()
            && self.calc_step_follows_at(0)
    }
    /// The layout of calc steps saved at `column` (Lean's `withPosition` around the steps,
    /// also inside brackets): application arguments start right of it.
    fn calc_step_layout(&self, column: usize) -> super::tactic_block::LayoutState {
        let mut layout = self.layout();
        layout.position = Some(column);
        layout.arg_col_gt = true;
        layout
    }
    /// Split the relation of a calc step into its sides.
    fn calc_step(
        term: Located<SurfaceExpr>,
        proof: Located<SurfaceExpr>,
    ) -> Result<CalcStep, ParseError> {
        let span = term.span.clone();
        if let SurfaceExpr::App(f, rhs) = term.value {
            if let SurfaceExpr::App(head, lhs) = f.value {
                if let SurfaceExpr::Var(name) = &head.value {
                    let rel = infix_symbol(name).map_or_else(|| name.clone(), str::to_string);
                    return Ok(CalcStep {
                        lhs: *lhs,
                        rel,
                        rhs: *rhs,
                        proof,
                    });
                }
            }
        }
        Err(syntax_error(
            "a calc step must state a relation `a R b` (an operator or a named relation)",
            span,
        ))
    }
}
