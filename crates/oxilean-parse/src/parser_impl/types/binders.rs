//! The binder parser of the whole grammar.
//!
//! One parser reads the binders of declaration signatures (`theorem`,
//! `def`, `instance`, …), of block headers (`structure`, `class`,
//! `inductive`), of fields and constructors, and of the binder terms `fun`,
//! `∀` / `forall`, `∃` and the `variable` command:
//!
//! ```text
//! (x y : T)          explicit
//! (x : T := v)       explicit with a default value: type `optParam T v`
//! (h : p := by tac)  the same with a tactic block as the default
//! {x y : T}  {x}     implicit, typed or not
//! ⦃x : T⦄  {{x : T}} strict implicit (two spellings)
//! [C a]              anonymous instance binder (named `_`)
//! [inst : C a]       named instance binder
//! x  _               a bare name, a bare hole
//! ```
//!
//! Inside a group the OxiLean form `(x : A, y : B)` is still read (see
//! [`Parser::parse_binder_group`]).
//!
//! Where the binders end depends on the context ([`BinderStops`]): the
//! binders of a term end at the first token that cannot start a binder; the
//! binders of a declaration head also end before an item stop (a declaration
//! keyword, a contextual declaration keyword that starts its line, a
//! `deriving` clause), before a token that starts a line at or left of the
//! head's own line (see [`Parser::ends_item_at`]), and before the words
//! `extends` / `deriving`.

use super::*;

/// Name of the constant that carries the default value of an explicit
/// binder: `(x : T := v)` has type `optParam T v`, as in Lean 4.
pub(super) const OPT_PARAM: &str = "optParam";

/// Give `binder` the default value `default`: its type `T` becomes
/// `optParam T default` (an untyped binder gets `optParam _ default`).
fn with_default(binder: &mut Binder, default: &Located<SurfaceExpr>) {
    let span = default.span.clone();
    let ty = match binder.ty.take() {
        Some(ty) => *ty,
        None => Located::new(SurfaceExpr::Hole, span.clone()),
    };
    let head = Located::new(SurfaceExpr::Var(OPT_PARAM.to_string()), span.clone());
    let applied = Located::new(SurfaceExpr::App(Box::new(head), Box::new(ty)), span.clone());
    binder.ty = Some(Box::new(Located::new(
        SurfaceExpr::App(Box::new(applied), Box::new(default.clone())),
        span,
    )));
}

/// Bracket kind of a binder or field group being parsed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    /// `( … )`
    Paren,
    /// `{ … }`
    Brace,
    /// `⦃ … ⦄`
    Strict,
    /// `{{ … }}`
    DoubleBrace,
    /// `[ … ]`
    Bracket,
}

impl Group {
    /// Binder kind of the group.
    pub(super) fn binder_kind(self) -> BinderKind {
        match self {
            Group::Paren => BinderKind::Default,
            Group::Brace => BinderKind::Implicit,
            Group::Strict | Group::DoubleBrace => BinderKind::StrictImplicit,
            Group::Bracket => BinderKind::Instance,
        }
    }
    /// Closing tokens of the group.
    fn closers(self) -> &'static [TokenKind] {
        match self {
            Group::Paren => &[TokenKind::RParen],
            Group::Brace => &[TokenKind::RBrace],
            Group::Strict => &[TokenKind::RStrictBrace],
            Group::DoubleBrace => &[TokenKind::RBrace, TokenKind::RBrace],
            Group::Bracket => &[TokenKind::RBracket],
        }
    }
}

/// Where a list of binders ends besides the first token that cannot start
/// a binder.
#[derive(Clone, Copy)]
pub(super) struct BinderStops {
    /// Column of the line the item starts on: a token that starts a line at
    /// or left of it ends the binders (0: no such rule).
    indent: usize,
    /// Whether the binders belong to a declaration (a head, a field, a
    /// constructor): they then also end at an item stop and before the
    /// words `extends` and `deriving`.
    in_declaration: bool,
}

impl BinderStops {
    /// The binders of a term (`fun`, `∀`, `∃`) or of `variable`.
    pub(super) const TERM: BinderStops = BinderStops {
        indent: 0,
        in_declaration: false,
    };
    /// The binders of a declaration item whose line starts at column
    /// `indent` (0 inside brackets).
    pub(super) fn declaration(indent: usize) -> Self {
        BinderStops {
            indent,
            in_declaration: true,
        }
    }
}

impl Parser {
    /// Whether the current token opens a binder group: `(`, `{`, `⦃`, `[`.
    pub(super) fn at_group_open(&self) -> bool {
        matches!(
            self.current().kind,
            TokenKind::LParen | TokenKind::LBrace | TokenKind::LStrictBrace | TokenKind::LBracket
        )
    }
    /// A binder name: an identifier that is not a token of the environment.
    /// Lean's `binderIdent` is `ident <|> hole`, and an identifier-shaped
    /// token (`π` after `notation "π" => …`) is no identifier: `def t (π :
    /// Nat)` is an error there.
    pub(super) fn parse_binder_ident(&mut self) -> Result<String, ParseError> {
        if let TokenKind::Ident(name) = &self.current().kind {
            if self.env.is_token(name) {
                return Err(ParseError::unexpected(
                    vec!["identifier".to_string()],
                    self.current().kind.clone(),
                    self.current().span.clone(),
                ));
            }
        }
        self.parse_ident()
    }
    /// The binders of a term or of `variable`: see [`BinderStops::TERM`].
    pub(super) fn parse_term_binders(&mut self) -> Result<Vec<Binder>, ParseError> {
        self.parse_binder_list(BinderStops::TERM)
    }
    /// The binders of a declaration head, a block header, a field or a
    /// constructor whose line starts at column `indent`.
    pub(super) fn parse_block_binders(&mut self, indent: usize) -> Result<Vec<Binder>, ParseError> {
        self.parse_binder_list(BinderStops::declaration(indent))
    }
    /// Binders — bracket groups and bare names — up to the first token that
    /// cannot start one or that `stops` ends the list at.
    pub(super) fn parse_binder_list(
        &mut self,
        stops: BinderStops,
    ) -> Result<Vec<Binder>, ParseError> {
        let mut binders = Vec::new();
        loop {
            if stops.in_declaration
                && (self.ends_item_at(self.pos, stops.indent) || self.block_item_stop_at(self.pos))
            {
                break;
            }
            match &self.current().kind {
                TokenKind::LParen
                | TokenKind::LBrace
                | TokenKind::LStrictBrace
                | TokenKind::LBracket => self.parse_binder_bracket_group(&mut binders)?,
                // An identifier-shaped token of the environment is no binder
                // name: it ends the binders, as Lean's `binderIdent` fails
                // on it.
                TokenKind::Ident(s)
                    if !(stops.in_declaration && (s == "extends" || s == "deriving"))
                        && !self.env.is_token(s) =>
                {
                    let name = self.parse_ident()?;
                    binders.push(Binder {
                        name,
                        ty: None,
                        info: BinderKind::Default,
                    });
                }
                TokenKind::Underscore => {
                    self.advance();
                    binders.push(Binder {
                        name: "_".to_string(),
                        ty: None,
                        info: BinderKind::Default,
                    });
                }
                _ => break,
            }
        }
        Ok(binders)
    }
    /// One bracketed binder group, its binders appended to `binders`.
    pub(super) fn parse_binder_bracket_group(
        &mut self,
        binders: &mut Vec<Binder>,
    ) -> Result<(), ParseError> {
        let group = self.open_group()?;
        if group == Group::Bracket && !self.named_group_follows() {
            let ty = self.parse_expr()?;
            binders.push(Binder {
                name: "_".to_string(),
                ty: Some(Box::new(ty)),
                info: BinderKind::Instance,
            });
        } else {
            let first = binders.len();
            self.parse_binder_group(binders, group.binder_kind())?;
            if group == Group::Paren && self.consume(TokenKind::Assign) {
                let default = self.parse_expr()?;
                for binder in &mut binders[first..] {
                    with_default(binder, &default);
                }
            }
        }
        self.close_group(group)
    }
    /// Whether the inside of a group starts with names followed by `:`
    /// (`x y : T`), as opposed to a bare term (`C a`).
    pub(super) fn named_group_follows(&self) -> bool {
        let mut i = self.pos;
        while matches!(
            self.token_at(i).kind,
            TokenKind::Ident(_) | TokenKind::Underscore
        ) {
            i += 1;
        }
        i > self.pos && self.token_at(i).kind == TokenKind::Colon
    }
    /// Consume the opening token(s) of a group.
    pub(super) fn open_group(&mut self) -> Result<Group, ParseError> {
        let group = match self.current().kind {
            TokenKind::LParen => Group::Paren,
            TokenKind::LBrace if self.peek().kind == TokenKind::LBrace => Group::DoubleBrace,
            TokenKind::LBrace => Group::Brace,
            TokenKind::LStrictBrace => Group::Strict,
            TokenKind::LBracket => Group::Bracket,
            _ => {
                return Err(ParseError::unexpected(
                    vec![
                        "(".to_string(),
                        "{".to_string(),
                        "\u{2983}".to_string(),
                        "[".to_string(),
                    ],
                    self.current().kind.clone(),
                    self.current().span.clone(),
                ))
            }
        };
        self.advance();
        if group == Group::DoubleBrace {
            self.advance();
        }
        Ok(group)
    }
    /// Consume the closing token(s) of a group.
    pub(super) fn close_group(&mut self, group: Group) -> Result<(), ParseError> {
        for closer in group.closers() {
            self.expect(closer.clone())?;
        }
        Ok(())
    }
}
