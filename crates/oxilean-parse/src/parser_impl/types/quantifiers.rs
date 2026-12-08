//! The binder notations of Lean's core that expand into a combinator applied to a `fun`:
//! `∃` / `exists`, `Σ`, `Σ'`, the bracketed `(x : A) × B` / `(x : A) ×' B`, and the binder
//! predicates `∃ x > 0, p x` / `∀ x ∈ s, p x`.
//!
//! Lean (`Init/NotationExtra.lean`, v4.37.0-rc1):
//!
//! ```text
//! syntax unbracketedExplicitBinders := (ppSpace binderIdent)+ (" : " term)?
//! syntax bracketedExplicitBinders   := "(" withoutPosition((binderIdent ppSpace)+ ": " term) ")"
//! syntax explicitBinders            := (ppSpace bracketedExplicitBinders)+ <|> unbracketedExplicitBinders
//! macro "∃" xs:explicitBinders ", " b:term : term => expandExplicitBinders ``Exists xs b
//! macro "exists" xs:explicitBinders ", " b:term : term => expandExplicitBinders ``Exists xs b
//! macro "Σ" xs:explicitBinders ", " b:term : term => expandExplicitBinders ``Sigma xs b
//! macro "Σ'" xs:explicitBinders ", " b:term : term => expandExplicitBinders ``PSigma xs b
//! macro:35 xs:bracketedExplicitBinders " × " b:term:35  : term => expandBracketedBinders ``Sigma xs b
//! macro:35 xs:bracketedExplicitBinders " ×' " b:term:35 : term => expandBracketedBinders ``PSigma xs b
//! ```
//!
//! `expandExplicitBindersAux` builds one combinator per binder, innermost last:
//! `∃ a b : T, p` is `Exists fun (a : T) => Exists fun (b : T) => p`, and a `_` binder is
//! `fun _ => …`. The binders are only names and `(names : type)` groups: `{…}`, `[…]`, a
//! group without a type and a mix of bracketed and bare binders are parse errors there.
//!
//! The binder predicates (`Init/BinderPredicates.lean`): `"∃ " binderIdent binderPred ", "
//! term` expands to `∃ x, satisfies_binder_pred% x pred ∧ p` and the `∀` form to `∀ x,
//! satisfies_binder_pred% x pred → p`; `satisfies_binder_pred% x (op y)` is `x op y` for the
//! operators declared with `binder_predicate` there (`>` `≥` `<` `≤` `≠` `∈` `∉` `⊆` `⊂` `⊇`
//! `⊃`). A `_` binder is named `x` (Lean's hygiene then shows it as `x✝`).

/// The name of a `_` binder of an explicit binder notation: Lean's hygienic `x✝`.
const HOLE_BINDER: &str = "x\u{271d}";

use super::pratt::notation_tree;
use super::*;
use crate::notation_system::NotationItem;
use crate::tokens::keys::token_key;
use crate::tokens::Span;

/// The operators of core Lean's `binder_predicate` commands (`Init/BinderPredicates.lean`,
/// lines 55-87), each matched by its exact spelling (`<=` is no binder predicate).
pub(super) const BINDER_PREDICATES: &[&str] = &[
    ">", "\u{2265}", "<", "\u{2264}", "\u{2260}", "\u{2208}", "\u{2209}", "\u{2286}", "\u{2282}",
    "\u{2287}", "\u{2283}",
];

/// The combinator a binder notation applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Combinator {
    /// `∃` / `exists`
    Exists,
    /// `Σ` and `(x : A) × B`
    Sigma,
    /// `Σ'` and `(x : A) ×' B`
    PSigma,
}

impl Combinator {
    /// The constant Lean applies (`expandExplicitBinders ``Exists`, …).
    fn constant(self) -> &'static str {
        match self {
            Combinator::Exists => "Exists",
            Combinator::Sigma => "Sigma",
            Combinator::PSigma => "PSigma",
        }
    }
}

/// The two quantifiers that take a binder predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Quantifier {
    /// `∃ x pred, p` is `∃ x, x pred ∧ p`.
    Exists,
    /// `∀ x pred, p` is `∀ x, x pred → p`.
    Forall,
}

impl Parser {
    /// `∃ binders, body` / `exists binders, body`, and `∃ x pred, body`.
    pub(super) fn parse_exists(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Exists)?;
        if self.binder_predicate_follows() {
            return self.parse_binder_predicate(start, Quantifier::Exists);
        }
        self.parse_explicit_binder_notation(start, Combinator::Exists)
    }

    /// `Σ binders, body` / `Σ' binders, body` (the current token is `Σ` or `Σ'`).
    pub(super) fn parse_sigma(
        &mut self,
        combinator: Combinator,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.advance();
        self.parse_explicit_binder_notation(start, combinator)
    }

    /// The text of the current token when it is `Σ` or `Σ'`.
    pub(super) fn sigma_combinator(&self) -> Option<Combinator> {
        match &self.current().kind {
            TokenKind::Symbol(s) if s == "\u{03A3}" => Some(Combinator::Sigma),
            TokenKind::Symbol(s) if s == "\u{03A3}'" => Some(Combinator::PSigma),
            _ => None,
        }
    }

    /// `explicitBinders ", " term` after the notation's keyword, expanded with `combinator`.
    fn parse_explicit_binder_notation(
        &mut self,
        start: Span,
        combinator: Combinator,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let binders = self.parse_explicit_binders()?;
        self.expect(TokenKind::Comma)?;
        let body = self.parse_expr()?;
        let span = start.merge(&body.span);
        Ok(nest_combinator(combinator, binders, body, &span))
    }

    /// Lean's `explicitBinders`: one or more `(names : type)` groups, or names with an
    /// optional `: type` (see the module documentation).
    fn parse_explicit_binders(&mut self) -> Result<Vec<Binder>, ParseError> {
        let mut binders = Vec::new();
        if self.check(&TokenKind::LParen) {
            while self.check(&TokenKind::LParen) {
                self.parse_bracketed_explicit_binders(&mut binders)?;
            }
            return Ok(binders);
        }
        while let Some(name) = self.explicit_binder_ident()? {
            binders.push(Binder {
                name,
                ty: None,
                info: BinderKind::Default,
            });
        }
        if binders.is_empty() {
            return Err(self.expected_binder_start());
        }
        if self.consume(TokenKind::Colon) {
            let ty = self.parse_expr()?;
            for binder in &mut binders {
                binder.ty = Some(Box::new(ty.clone()));
            }
        }
        Ok(binders)
    }

    /// One `(names : type)` group of [`Parser::parse_explicit_binders`], appended to
    /// `binders`. The type is required (Lean: "expected ':'").
    fn parse_bracketed_explicit_binders(
        &mut self,
        binders: &mut Vec<Binder>,
    ) -> Result<(), ParseError> {
        self.expect(TokenKind::LParen)?;
        self.without_position(|p| {
            let mut names = Vec::new();
            while let Some(name) = p.explicit_binder_ident()? {
                names.push(name);
            }
            if names.is_empty() {
                return Err(p.expected_binder_start());
            }
            if !p.check(&TokenKind::Colon) {
                return Err(ParseError::unexpected(
                    vec![":".to_string()],
                    p.current().kind.clone(),
                    p.current().span.clone(),
                ));
            }
            p.advance();
            let ty = p.parse_expr()?;
            for name in names {
                binders.push(Binder {
                    name,
                    ty: Some(Box::new(ty.clone())),
                    info: BinderKind::Default,
                });
            }
            Ok(())
        })?;
        self.expect(TokenKind::RParen)?;
        Ok(())
    }

    /// Lean's `binderIdent` (`ident <|> hole`) at the current token, consumed; `None` when
    /// the token is neither.
    fn explicit_binder_ident(&mut self) -> Result<Option<String>, ParseError> {
        match &self.current().kind {
            // Lean's `expandExplicitBinders` makes `fun _ => …` of a `_` binder, whose name is
            // the hygienic `x✝` (shown as `x` in the binder of the quantifier).
            TokenKind::Underscore => {
                self.advance();
                Ok(Some(HOLE_BINDER.to_string()))
            }
            TokenKind::Ident(name) if !self.env.is_token(name) => {
                Ok(Some(self.parse_binder_ident()?))
            }
            _ => Ok(None),
        }
    }

    /// Lean's error where an explicit binder must start: "expected '(', '_' or identifier".
    fn expected_binder_start(&self) -> ParseError {
        ParseError::unexpected(
            vec!["(".to_string(), "_".to_string(), "identifier".to_string()],
            self.current().kind.clone(),
            self.current().span.clone(),
        )
    }

    /// Whether the tokens after the quantifier are `binderIdent binderPred`: a name or `_`
    /// followed by one of [`BINDER_PREDICATES`] (by its exact spelling).
    pub(super) fn binder_predicate_follows(&self) -> bool {
        let named = match &self.current().kind {
            TokenKind::Underscore => true,
            TokenKind::Ident(name) => !self.env.is_token(name),
            _ => false,
        };
        named && {
            let op = self.token_text(self.peek());
            BINDER_PREDICATES.contains(&op.as_str())
        }
    }

    /// `∃ x pred, body` / `∀ x pred, body` after the quantifier's keyword (see the module
    /// documentation).
    pub(super) fn parse_binder_predicate(
        &mut self,
        start: Span,
        quantifier: Quantifier,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let name_span = self.current().span.clone();
        let name = match self.explicit_binder_ident()? {
            Some(n) if n == HOLE_BINDER => "x".to_string(),
            Some(n) => n,
            None => return Err(self.expected_binder_start()),
        };
        let op_token = self.current().clone();
        let op = self.token_text(&op_token);
        self.advance();
        let rhs = self.parse_expr()?;
        self.expect(TokenKind::Comma)?;
        let body = self.parse_expr()?;
        let span = start.merge(&body.span);
        let var = Located::new(SurfaceExpr::Var(name.clone()), name_span.clone());
        let pred_span = name_span.merge(&rhs.span);
        let pred = self.binary_notation(&op, var, rhs, pred_span.clone(), op_token.span)?;
        let inner = match quantifier {
            Quantifier::Exists => {
                let and_span = pred_span.merge(&body.span);
                self.binary_notation("\u{2227}", pred, body, and_span, span.clone())?
            }
            Quantifier::Forall => Located::new(
                SurfaceExpr::Pi(
                    vec![Binder {
                        name: "_".to_string(),
                        ty: Some(Box::new(pred)),
                        info: BinderKind::Default,
                    }],
                    Box::new(body),
                ),
                span.clone(),
            ),
        };
        let binder = Binder {
            name,
            ty: None,
            info: BinderKind::Default,
        };
        Ok(match quantifier {
            Quantifier::Exists => nest_combinator(Combinator::Exists, vec![binder], inner, &span),
            Quantifier::Forall => {
                Located::new(SurfaceExpr::Pi(vec![binder], Box::new(inner)), span)
            }
        })
    }

    /// The tree of `lhs op rhs` as the term parser builds it: the active infix notation of the
    /// environment whose atom is `op` (its legacy shape or a notation node).
    fn binary_notation(
        &self,
        op: &str,
        lhs: Located<SurfaceExpr>,
        rhs: Located<SurfaceExpr>,
        span: Span,
        op_span: Span,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let key = crate::tokens::keys::atom_key(op);
        let def = self.env.trailing(&key).into_iter().find(|reg| {
            matches!(
                reg.def.items.as_slice(),
                [NotationItem::Term { .. }, NotationItem::Atom(atom), NotationItem::Term { .. }]
                    if atom.texts.iter().any(|t| t == op)
            )
        });
        match def {
            Some(reg) => notation_tree(&reg.def, vec![lhs, rhs], span, op_span),
            None => Err(crate::error_impl::other_error(
                format!("the operator `{op}` of this binder predicate is not a notation of the environment"),
                op_span,
            )),
        }
    }

    /// Whether the current `(` starts Lean's `bracketedExplicitBinders " × " term:35` (or
    /// `" ×' "`): `( names : type )` followed by `×` / `×'`, at a precedence of 35 or less.
    /// Returns the combinator.
    pub(super) fn sigma_type_follows(&self) -> Option<Combinator> {
        if self.leading_prec > 35 || !self.check(&TokenKind::LParen) {
            return None;
        }
        let mut i = self.pos + 1;
        let first = i;
        while matches!(
            self.token_at(i).kind,
            TokenKind::Ident(_) | TokenKind::Underscore
        ) {
            i += 1;
        }
        if i == first || self.token_at(i).kind != TokenKind::Colon {
            return None;
        }
        let mut depth = 0usize;
        loop {
            match self.token_at(i).kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen if depth == 0 => break,
                TokenKind::RParen => depth -= 1,
                TokenKind::Eof => return None,
                _ => {}
            }
            i += 1;
        }
        match token_key(&self.token_at(i + 1).kind) {
            Some("\u{00D7}") => Some(Combinator::Sigma),
            Some("\u{00D7}'") => Some(Combinator::PSigma),
            _ => None,
        }
    }

    /// `(names : type) × body` / `(names : type) ×' body` (see
    /// [`Parser::sigma_type_follows`]).
    pub(super) fn parse_sigma_type(
        &mut self,
        combinator: Combinator,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        let mut binders = Vec::new();
        self.parse_bracketed_explicit_binders(&mut binders)?;
        self.advance();
        let body = self.parse_expr_prec(35)?;
        let span = start.merge(&body.span);
        Ok(nest_combinator(combinator, binders, body, &span))
    }

    /// The `∀` binders with Lean's rule for a type after them (`expandForall` /
    /// `expandFun`, `Lean/Elab/Binders.lean`): `∀ a b : T, p` gives every binder the type
    /// `T`; a bracketed binder before `: T` is an error at `T`, "unexpected type ascription".
    pub(super) fn parse_binders_opt_type(&mut self) -> Result<Vec<Binder>, ParseError> {
        let first = self.pos;
        let mut binders = self.parse_term_binders()?;
        let bracketed = (first..self.pos).any(|i| {
            matches!(
                self.token_at(i).kind,
                TokenKind::LParen
                    | TokenKind::LBrace
                    | TokenKind::LStrictBrace
                    | TokenKind::LBracket
            )
        });
        if !binders.is_empty() && self.consume(TokenKind::Colon) {
            let ty = self.parse_expr()?;
            if bracketed {
                return Err(crate::error_impl::other_error(
                    "unexpected type ascription",
                    ty.span,
                ));
            }
            for binder in &mut binders {
                binder.ty = Some(Box::new(ty.clone()));
            }
        }
        Ok(binders)
    }
}

/// `combinator fun b₁ => combinator fun b₂ => … body`, one application per binder (Lean's
/// `expandExplicitBindersAux`). Every node gets the span of the whole notation.
fn nest_combinator(
    combinator: Combinator,
    binders: Vec<Binder>,
    body: Located<SurfaceExpr>,
    span: &Span,
) -> Located<SurfaceExpr> {
    let mut acc = body;
    for binder in binders.into_iter().rev() {
        let head = Located::new(
            SurfaceExpr::Var(combinator.constant().to_string()),
            span.clone(),
        );
        let lam = Located::new(SurfaceExpr::Lam(vec![binder], Box::new(acc)), span.clone());
        acc = Located::new(
            SurfaceExpr::App(Box::new(head), Box::new(lam)),
            span.clone(),
        );
    }
    acc
}
