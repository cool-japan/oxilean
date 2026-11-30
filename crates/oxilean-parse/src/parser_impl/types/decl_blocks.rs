//! Declarations that keep a body: `structure`, `class` (with
//! `class inductive` and `class abbrev`), `inductive` and `alias`.
//!
//! ```text
//! structure Name.{u} binders [: Sort] [extends [toP :] P, …]
//!     [where [modifier] mk :: field…] [deriving C, …]
//! class …                       -- the same grammar
//! class inductive …             -- the grammar of `inductive`
//! class abbrev Name binders [: Sort] := P₁, P₂, …
//! inductive Name.{u} binders [: T] [where] (| [modifier] c binders [: T])* [deriving C, …]
//! alias new := old
//! alias ⟨mp, mpr⟩ := old        -- either name may be `_`
//! ```
//!
//! A field is a bracket group — `(names binders : T := v)`, `{…}`, `[…]`,
//! `{{…}}` — or the unbracketed `name binders : T := v` of the usual
//! one-field-per-line layout (one name, as in Lean 4: `f x : T` is the
//! field `f` with the binder `x`, `(f x : T)` the two fields `f` and `x`).
//! An unbracketed field ends where the next item starts: an identifier
//! followed by `:` on the same line (OxiLean's one-line layout
//! `where x : Nat y : Nat`), or a token that starts a line at or left of
//! the field's own column.
//!
//! In the same way, the binders and terms of a header or of a constructor
//! end at a token that starts a line at or left of the line the header or
//! the constructor's `|` starts on, so the next command is never taken as
//! a binder or an argument (see [`Parser::ends_item_at`]).
//!
//! `alias`, `extends` and `deriving` are contextual keywords: `alias` starts
//! a declaration only when the tokens after it fit the command (see
//! [`Parser::alias_follows_at`]), `extends` only right after a block
//! header, and `deriving` only after a block when a class name follows.
//! Everywhere else they are ordinary identifiers.
//!
//! An explicit binder may carry a default value, `(x : T := v)`; as in
//! Lean 4 the binder's type is then `optParam T v` (see [`OPT_PARAM`]).
//!
//! The parts of a declaration whose end is not marked by a token the
//! expression parser stops at — a header sort before `extends`, a type
//! before `deriving`, an unbracketed field — are parsed by a sub-parser
//! over exactly their tokens ([`Parser::parse_bounded`]); the sub-parser
//! must consume all of them, so nothing is skipped.

use super::*;
use crate::tokens::{Span, Token};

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
enum Group {
    /// `( … )`
    Paren,
    /// `{ … }`
    Brace,
    /// `{{ … }}`
    DoubleBrace,
    /// `[ … ]`
    Bracket,
}

impl Group {
    /// Binder kind of the group.
    fn binder_kind(self) -> BinderKind {
        match self {
            Group::Paren => BinderKind::Default,
            Group::Brace => BinderKind::Implicit,
            Group::DoubleBrace => BinderKind::StrictImplicit,
            Group::Bracket => BinderKind::Instance,
        }
    }
    /// Closing tokens of the group.
    fn closers(self) -> &'static [TokenKind] {
        match self {
            Group::Paren => &[TokenKind::RParen],
            Group::Brace => &[TokenKind::RBrace],
            Group::DoubleBrace => &[TokenKind::RBrace, TokenKind::RBrace],
            Group::Bracket => &[TokenKind::RBracket],
        }
    }
}

impl Parser {
    // ------------------------------------------------------------ tokens

    /// The token at absolute index `i` (the final `Eof` past the end).
    pub(super) fn token_at(&self, i: usize) -> &Token {
        match self.tokens.get(i) {
            Some(tok) => tok,
            None => self.current_or_last(),
        }
    }
    /// The last token of the stream (the `Eof`).
    fn current_or_last(&self) -> &Token {
        match self.tokens.last() {
            Some(tok) => tok,
            None => self.current(),
        }
    }
    /// Whether the token at `i` is the first token on its line.
    fn starts_line_at(&self, i: usize) -> bool {
        match i.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.line < self.token_at(i).span.line,
            None => true,
        }
    }
    /// Column of the first token on the line of the token at `i`.
    fn line_indent_at(&self, i: usize) -> usize {
        let line = self.token_at(i).span.line;
        let mut first = i.min(self.tokens.len().saturating_sub(1));
        while first > 0
            && self
                .tokens
                .get(first - 1)
                .is_some_and(|t| t.span.line == line)
        {
            first -= 1;
        }
        self.token_at(first).span.column
    }
    /// Whether the token at `i` starts a line at or left of column
    /// `indent`, which ends the current part of a block declaration: the
    /// continuation lines of a header, a constructor or a field are
    /// indented further than the line the item starts on, so the next
    /// command (`private def …`, `universe u`, …) is not taken as a binder
    /// or as an argument. An `indent` of 0 disables the rule (inside
    /// brackets).
    fn ends_item_at(&self, i: usize, indent: usize) -> bool {
        indent > 0 && self.starts_line_at(i) && self.token_at(i).span.column <= indent
    }
    /// Whether the token at `i` is the identifier `word`.
    fn ident_at(&self, i: usize, word: &str) -> bool {
        matches!(&self.token_at(i).kind, TokenKind::Ident(s) if s == word)
    }
    /// Whether a `deriving` clause starts at `i`: `deriving` followed by a
    /// class name.
    fn deriving_at(&self, i: usize) -> bool {
        self.ident_at(i, "deriving") && matches!(self.token_at(i + 1).kind, TokenKind::Ident(_))
    }
    /// Whether the tokens after `alias` at index `i` fit the command:
    /// `⟨`, or a (dotted) name followed by `:=`.
    pub(super) fn alias_follows_at(&self, i: usize) -> bool {
        if self.token_at(i).kind == TokenKind::LAngle {
            return true;
        }
        let mut j = i;
        loop {
            if !matches!(self.token_at(j).kind, TokenKind::Ident(_)) {
                return false;
            }
            match self.token_at(j + 1).kind {
                TokenKind::Assign => return true,
                TokenKind::Dot => j += 2,
                _ => return false,
            }
        }
    }
    /// Whether the token at `i` ends the item being parsed whatever the
    /// item is: a declaration keyword, `end`, a contextual declaration
    /// keyword that starts its line, or a `deriving` clause.
    fn block_item_stop_at(&self, i: usize) -> bool {
        let tok = self.token_at(i);
        if tok.kind == TokenKind::Eof || tok.kind == TokenKind::End {
            return true;
        }
        if self.contextual_decl_start_at(i) {
            return self.starts_line_at(i);
        }
        self.is_decl_start_at(i) || self.deriving_at(i)
    }
    /// Index of the first token at or after the current one that is at
    /// bracket depth 0 and for which `stop` holds, or of the closer of an
    /// enclosing bracket, or of the end of input.
    fn find_bound(&self, stop: impl Fn(&Parser, usize) -> bool) -> usize {
        let mut depth = 0usize;
        let mut i = self.pos;
        loop {
            let kind = &self.token_at(i).kind;
            if *kind == TokenKind::Eof {
                return i;
            }
            if depth == 0 && stop(self, i) {
                return i;
            }
            match kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket | TokenKind::LAngle => {
                    depth += 1
                }
                TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket | TokenKind::RAngle => {
                    if depth == 0 {
                        return i;
                    }
                    depth -= 1;
                }
                _ => {}
            }
            i += 1;
        }
    }
    /// Run `f` on a sub-parser that sees exactly the tokens from the current
    /// one up to (not including) index `end`, require it to consume all of
    /// them, and continue after them.
    fn parse_bounded<T>(
        &mut self,
        end: usize,
        f: impl FnOnce(&mut Parser) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        let end = end.clamp(self.pos, self.tokens.len().saturating_sub(1));
        let mut tokens: Vec<Token> = self.tokens[self.pos..end].to_vec();
        let end_span = self.token_at(end).span.clone();
        tokens.push(Token::new(TokenKind::Eof, end_span));
        let mut sub = Parser::new(tokens);
        let value = f(&mut sub)?;
        if !sub.is_eof() {
            return Err(ParseError::unexpected(
                vec!["end of the item".to_string()],
                sub.current().kind.clone(),
                sub.current().span.clone(),
            ));
        }
        self.pos = end;
        Ok(value)
    }
    /// Parse an expression that ends at the first depth-0 token for which
    /// `stop` holds, at a general item stop, or at a token that starts a
    /// line at or left of column `indent` (see [`Parser::ends_item_at`]).
    fn parse_expr_until(
        &mut self,
        indent: usize,
        stop: impl Fn(&Parser, usize) -> bool,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        let end = self
            .find_bound(|p, i| stop(p, i) || p.block_item_stop_at(i) || p.ends_item_at(i, indent));
        self.parse_bounded(end, |sub| sub.parse_expr())
    }

    // ------------------------------------------------------------- names

    /// Parse a declaration name, possibly dotted (`Foo.bar`); the parts are
    /// joined with `.`. A `.{` after the name is left for the universe
    /// parameters.
    fn parse_decl_name(&mut self) -> Result<String, ParseError> {
        let mut name = self.parse_ident()?;
        while self.check(&TokenKind::Dot) && matches!(self.peek().kind, TokenKind::Ident(_)) {
            self.advance();
            name.push('.');
            name.push_str(&self.parse_ident()?);
        }
        Ok(name)
    }
    /// Universe parameters of a block declaration: Lean's `Name.{u, v}`, or
    /// OxiLean's `Name {u, v}` / `Name {u}` when the braces hold
    /// comma-separated identifiers and nothing else.
    fn parse_block_univ_params(&mut self) -> Result<Vec<String>, ParseError> {
        if self.check(&TokenKind::Dot) && self.peek().kind == TokenKind::LBrace {
            self.advance();
            return self.parse_univ_params();
        }
        if self.check(&TokenKind::LBrace) && self.legacy_univ_params_follow() {
            return self.parse_univ_params();
        }
        Ok(Vec::new())
    }
    /// Whether `{ ident (, ident)* }` starts at the current token, right
    /// after the declaration name: the OxiLean universe list, read as the
    /// old block parser and the `def` parser read it (`structure S {u}`
    /// has universe `u`). A Lean 4 implicit binder in that position,
    /// `structure S {α} ...`, is therefore a universe here too; write
    /// `.{u}` for universes to keep both readings apart.
    fn legacy_univ_params_follow(&self) -> bool {
        let mut i = self.pos + 1;
        loop {
            if !matches!(self.token_at(i).kind, TokenKind::Ident(_)) {
                return false;
            }
            match self.token_at(i + 1).kind {
                TokenKind::Comma => i += 2,
                TokenKind::RBrace => return true,
                _ => return false,
            }
        }
    }
    /// A `private` / `protected` modifier followed by a name.
    fn parse_modifier(&mut self) -> Option<DeclModifier> {
        let modifier = match &self.current().kind {
            TokenKind::Ident(s) => DeclModifier::from_keyword(s),
            _ => None,
        }?;
        if matches!(self.peek().kind, TokenKind::Ident(_)) {
            self.advance();
            Some(modifier)
        } else {
            None
        }
    }

    // ----------------------------------------------------------- binders

    /// Binders of a block header or of a constructor: bracket groups and
    /// bare names. `[T]` is an anonymous instance binder (named `_`),
    /// `[x : T]` a named one. Stops before `extends` / `deriving`, before
    /// an item stop (a declaration keyword, a contextual declaration
    /// keyword that starts its line), before a token that starts a line at
    /// or left of column `indent` (see [`Parser::ends_item_at`]) and
    /// before any token that cannot start a binder.
    fn parse_block_binders(&mut self, indent: usize) -> Result<Vec<Binder>, ParseError> {
        let mut binders = Vec::new();
        loop {
            if self.ends_item_at(self.pos, indent) || self.block_item_stop_at(self.pos) {
                break;
            }
            match &self.current().kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => {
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
                        self.parse_binder_group(&mut binders, group.binder_kind())?;
                        if group == Group::Paren && self.consume(TokenKind::Assign) {
                            let default = self.parse_expr()?;
                            for binder in &mut binders[first..] {
                                with_default(binder, &default);
                            }
                        }
                    }
                    self.close_group(group)?;
                }
                TokenKind::Ident(s) if s != "extends" && s != "deriving" => {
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
    /// Whether the inside of a group starts with names followed by `:`
    /// (`x y : T`), as opposed to a bare term (`C a`).
    fn named_group_follows(&self) -> bool {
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
    fn open_group(&mut self) -> Result<Group, ParseError> {
        let group = match self.current().kind {
            TokenKind::LParen => Group::Paren,
            TokenKind::LBrace if self.peek().kind == TokenKind::LBrace => Group::DoubleBrace,
            TokenKind::LBrace => Group::Brace,
            TokenKind::LBracket => Group::Bracket,
            _ => {
                return Err(ParseError::unexpected(
                    vec!["(".to_string(), "{".to_string(), "[".to_string()],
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
    fn close_group(&mut self, group: Group) -> Result<(), ParseError> {
        for closer in group.closers() {
            self.expect(closer.clone())?;
        }
        Ok(())
    }

    // --------------------------------------------------------- structure

    /// Parse `structure …` / `class …`, including `class inductive` and
    /// `class abbrev`.
    pub(super) fn parse_structure_or_class(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let indent = self.line_indent_at(self.pos);
        let is_class = self.check(&TokenKind::Class);
        self.advance();
        if is_class && self.check(&TokenKind::Inductive) {
            return self.parse_inductive_from(start, indent, true);
        }
        if is_class && self.check_ident("abbrev") && matches!(self.peek().kind, TokenKind::Ident(_))
        {
            self.advance();
            return self.parse_class_abbrev(start, indent);
        }
        let name = self.parse_decl_name()?;
        let univ_params = self.parse_block_univ_params()?;
        let params = self.parse_block_binders(indent)?;
        let ty = if self.consume(TokenKind::Colon) {
            Some(self.parse_expr_until(indent, |p, i| {
                p.ident_at(i, "extends")
                    || matches!(
                        p.token_at(i).kind,
                        TokenKind::Where | TokenKind::Assign | TokenKind::Bar
                    )
            })?)
        } else {
            None
        };
        let mut extends = Vec::new();
        if self.check_ident("extends") {
            self.advance();
            loop {
                extends.push(self.parse_struct_parent(indent)?);
                if !self.consume(TokenKind::Comma) {
                    break;
                }
            }
        }
        let mut ctor = None;
        let mut fields = Vec::new();
        if self.consume(TokenKind::Where) {
            ctor = self.parse_struct_ctor()?;
            fields = self.parse_block_fields(indent)?;
        }
        let deriving = self.parse_deriving_clause()?;
        let end = self.prev_token_span();
        let decl = if is_class {
            Decl::ClassDecl {
                name,
                univ_params,
                params,
                ty,
                extends,
                ctor,
                fields,
                deriving,
            }
        } else {
            Decl::Structure {
                name,
                univ_params,
                params,
                ty,
                extends,
                ctor,
                fields,
                deriving,
            }
        };
        Ok(Located::new(decl, start.merge(&end)))
    }
    /// One parent of an `extends` clause: `P a` or `toP : P a`.
    fn parse_struct_parent(&mut self, indent: usize) -> Result<StructParent, ParseError> {
        let proj_name = if matches!(self.current().kind, TokenKind::Ident(_))
            && self.peek().kind == TokenKind::Colon
            && self.peek2().kind != TokenKind::Colon
        {
            let name = self.parse_ident()?;
            self.advance();
            Some(name)
        } else {
            None
        };
        let ty = self.parse_expr_until(indent, |p, i| {
            matches!(
                p.token_at(i).kind,
                TokenKind::Comma | TokenKind::Where | TokenKind::Assign
            )
        })?;
        Ok(StructParent { proj_name, ty })
    }
    /// The explicit constructor after `where`: `[modifier] name binders ::`.
    /// The binders (`toLp (p) ::`) change the binder kinds of parameters
    /// in the constructor's type. `None` (nothing consumed) when the block
    /// does not start with a constructor.
    fn parse_struct_ctor(&mut self) -> Result<Option<StructCtor>, ParseError> {
        let (modifier, name_at) = match &self.current().kind {
            TokenKind::Ident(s) => match DeclModifier::from_keyword(s) {
                Some(m) if matches!(self.peek().kind, TokenKind::Ident(_)) => {
                    (Some(m), self.pos + 1)
                }
                _ => (None, self.pos),
            },
            _ => return Ok(None),
        };
        let name = match &self.token_at(name_at).kind {
            TokenKind::Ident(s) => s.clone(),
            _ => return Ok(None),
        };
        let Some(colons_at) = self.ctor_colons_after(name_at + 1) else {
            return Ok(None);
        };
        self.pos = name_at + 1;
        let binders = if colons_at > self.pos {
            self.parse_block_binders(0)?
        } else {
            Vec::new()
        };
        self.expect(TokenKind::Colon)?;
        self.expect(TokenKind::Colon)?;
        Ok(Some(StructCtor {
            name,
            modifier,
            binders,
        }))
    }
    /// Position of the `::` of a constructor whose binder groups start at
    /// `i`: only bracket groups may come between the name and `::`.
    fn ctor_colons_after(&self, mut i: usize) -> Option<usize> {
        loop {
            match self.token_at(i).kind {
                TokenKind::Colon => {
                    return (self.token_at(i + 1).kind == TokenKind::Colon).then_some(i)
                }
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => {
                    let mut depth = 0usize;
                    loop {
                        match self.token_at(i).kind {
                            TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => {
                                depth += 1
                            }
                            TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket => {
                                depth = depth.checked_sub(1)?;
                                if depth == 0 {
                                    break;
                                }
                            }
                            TokenKind::Eof => return None,
                            _ => {}
                        }
                        i += 1;
                    }
                    i += 1;
                }
                _ => return None,
            }
        }
    }
    /// The fields of a `where` block; `indent` is the column of the first
    /// token on the header's line. The fields end at an item stop or at a
    /// token that starts a line at or left of `indent` (the next command),
    /// see [`Parser::ends_item_at`].
    fn parse_block_fields(&mut self, indent: usize) -> Result<Vec<FieldDecl>, ParseError> {
        let mut fields = Vec::new();
        loop {
            if self.block_item_stop_at(self.pos) || self.ends_item_at(self.pos, indent) {
                break;
            }
            match &self.current().kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => {
                    fields.push(self.parse_bracketed_field()?);
                }
                TokenKind::Ident(_) => fields.push(self.parse_unbracketed_field()?),
                _ => break,
            }
        }
        Ok(fields)
    }
    /// The names at the start of a field (at least one).
    fn parse_field_names(&mut self) -> Result<Vec<String>, ParseError> {
        let mut names = vec![self.parse_ident()?];
        while let TokenKind::Ident(_) = &self.current().kind {
            names.push(self.parse_ident()?);
        }
        Ok(names)
    }
    /// `(names binders : T := v)`, `{…}`, `[…]` or `{{…}}`.
    fn parse_bracketed_field(&mut self) -> Result<FieldDecl, ParseError> {
        let group = self.open_group()?;
        let modifier = self.parse_modifier();
        let names = self.parse_field_names()?;
        let binders = self.parse_block_binders(0)?;
        let ty = if self.consume(TokenKind::Colon) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        let default = if self.consume(TokenKind::Assign) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        if ty.is_none() && default.is_none() {
            return Err(ParseError::unexpected(
                vec![":".to_string(), ":=".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ));
        }
        self.close_group(group)?;
        Ok(FieldDecl {
            names,
            modifier,
            binder_kind: group.binder_kind(),
            binders,
            ty,
            default,
        })
    }
    /// `name binders : T := v` without brackets. As in Lean 4, an
    /// unbracketed field has exactly one name: `f x y : T` is the field `f`
    /// with the (untyped) binders `x y`, while `(f x y : T)` declares three
    /// fields.
    fn parse_unbracketed_field(&mut self) -> Result<FieldDecl, ParseError> {
        let column = self.current().span.column;
        let modifier = self.parse_modifier();
        let names = vec![self.parse_ident()?];
        let binders = self.parse_block_binders(column)?;
        if !matches!(self.current().kind, TokenKind::Colon | TokenKind::Assign) {
            return Err(ParseError::unexpected(
                vec![":".to_string(), ":=".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ));
        }
        let end = self.unbracketed_field_end(column);
        let (ty, default) = self.parse_bounded(end, |sub| {
            let ty = if sub.consume(TokenKind::Colon) {
                Some(sub.parse_expr()?)
            } else {
                None
            };
            let default = if sub.consume(TokenKind::Assign) {
                Some(sub.parse_expr()?)
            } else {
                None
            };
            Ok((ty, default))
        })?;
        Ok(FieldDecl {
            names,
            modifier,
            binder_kind: BinderKind::Default,
            binders,
            ty,
            default,
        })
    }
    /// Index of the token that ends an unbracketed field whose first token
    /// is at `column`; the scan starts at the field's `:` / `:=`.
    ///
    /// The field ends at an item stop, at a token that starts a line at or
    /// left of `column`, or at `name :` on the same line when no binder
    /// (`∀ x : A, …`, `fun x : A => …`) is open at that point.
    fn unbracketed_field_end(&self, column: usize) -> usize {
        let first = self.pos + 1;
        let open_binder = std::cell::Cell::new(false);
        self.find_bound(|p, i| {
            if i < first {
                return false;
            }
            if p.block_item_stop_at(i) {
                return true;
            }
            if p.starts_line_at(i) && p.token_at(i).span.column <= column {
                return true;
            }
            match p.token_at(i).kind {
                TokenKind::Forall | TokenKind::Exists | TokenKind::Fun => open_binder.set(true),
                TokenKind::Comma | TokenKind::FatArrow | TokenKind::Arrow => open_binder.set(false),
                TokenKind::Ident(_) => {
                    let next_field = p.token_at(i + 1).kind == TokenKind::Colon
                        && p.token_at(i + 2).kind != TokenKind::Colon;
                    if next_field && !open_binder.get() {
                        return true;
                    }
                }
                _ => {}
            }
            false
        })
    }
    /// An optional `deriving C₁, C₂` clause (class names may be dotted).
    fn parse_deriving_clause(&mut self) -> Result<Vec<String>, ParseError> {
        let mut classes = Vec::new();
        if self.deriving_at(self.pos) {
            self.advance();
            loop {
                classes.push(self.parse_decl_name()?);
                if !self.consume(TokenKind::Comma) {
                    break;
                }
            }
        }
        Ok(classes)
    }
    /// `class abbrev Name binders [: Sort] := P₁, P₂, …` (after `abbrev`).
    fn parse_class_abbrev(
        &mut self,
        start: Span,
        indent: usize,
    ) -> Result<Located<Decl>, ParseError> {
        let name = self.parse_decl_name()?;
        let univ_params = self.parse_block_univ_params()?;
        let params = self.parse_block_binders(indent)?;
        let ty = if self.consume(TokenKind::Colon) {
            Some(self.parse_expr_until(indent, |p, i| p.token_at(i).kind == TokenKind::Assign)?)
        } else {
            None
        };
        self.expect(TokenKind::Assign)?;
        let mut parents = Vec::new();
        loop {
            parents.push(
                self.parse_expr_until(indent, |p, i| p.token_at(i).kind == TokenKind::Comma)?,
            );
            if !self.consume(TokenKind::Comma) {
                break;
            }
        }
        let end = self.prev_token_span();
        Ok(Located::new(
            Decl::ClassAbbrev {
                name,
                univ_params,
                params,
                ty,
                parents,
            },
            start.merge(&end),
        ))
    }

    // --------------------------------------------------------- inductive

    /// Parse `inductive …`.
    pub(super) fn parse_inductive(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let indent = self.line_indent_at(self.pos);
        self.parse_inductive_from(start, indent, false)
    }
    /// Parse an inductive type from its `inductive` keyword; `start` is the
    /// span of the first keyword (`class` for `class inductive`) and
    /// `indent` the column of the first token on its line.
    fn parse_inductive_from(
        &mut self,
        start: Span,
        indent: usize,
        is_class: bool,
    ) -> Result<Located<Decl>, ParseError> {
        self.expect(TokenKind::Inductive)?;
        let name = self.parse_decl_name()?;
        let univ_params = self.parse_block_univ_params()?;
        let params = self.parse_block_binders(indent)?;
        let ty = if self.consume(TokenKind::Colon) {
            Some(self.parse_expr_until(indent, |p, i| {
                matches!(
                    p.token_at(i).kind,
                    TokenKind::Where | TokenKind::Bar | TokenKind::Assign
                )
            })?)
        } else {
            None
        };
        self.consume(TokenKind::Where);
        let mut ctors = Vec::new();
        while self.check(&TokenKind::Bar) {
            let ctor_indent = self.line_indent_at(self.pos);
            self.advance();
            ctors.push(self.parse_constructor(ctor_indent)?);
        }
        let deriving = self.parse_deriving_clause()?;
        let end = self.prev_token_span();
        Ok(Located::new(
            Decl::Inductive {
                name,
                univ_params,
                params,
                indices: Vec::new(),
                ty,
                ctors,
                deriving,
                is_class,
            },
            start.merge(&end),
        ))
    }
    /// One constructor after its `|`: `[modifier] name binders [: T]`;
    /// `indent` is the column of the first token on the line of the `|`.
    fn parse_constructor(&mut self, indent: usize) -> Result<Constructor, ParseError> {
        // A constructor may be named by a word keyword: `| protected opaque`.
        let modifier = match self.parse_modifier() {
            Some(m) => Some(m),
            None if self.keyword_name_at(self.pos + 1).is_some() => {
                let m = match &self.current().kind {
                    TokenKind::Ident(s) => DeclModifier::from_keyword(s),
                    _ => None,
                };
                if m.is_some() {
                    self.advance();
                }
                m
            }
            None => None,
        };
        let name = match self.keyword_as_name() {
            Some(word) => {
                self.advance();
                word.to_string()
            }
            None => self.parse_decl_name()?,
        };
        let binders = self.parse_block_binders(indent)?;
        let ty = if self.consume(TokenKind::Colon) {
            Some(self.parse_expr_until(indent, |p, i| p.token_at(i).kind == TokenKind::Bar)?)
        } else {
            None
        };
        Ok(Constructor {
            name,
            modifier,
            binders,
            ty,
        })
    }

    /// The spelling of the current token when it is a keyword written as a
    /// word (`opaque`, `forall`, ...), which Lean accepts as a constructor
    /// name after `|` (`inductive Key where | opaque | forall`). A keyword
    /// written as a symbol (`∀`, `λ`) is not a name.
    fn keyword_as_name(&self) -> Option<&'static str> {
        self.keyword_name_at(self.pos)
    }
    /// [`Parser::keyword_as_name`] for the token at `i`.
    fn keyword_name_at(&self, i: usize) -> Option<&'static str> {
        let token = self.token_at(i);
        let word = match token.kind {
            TokenKind::Axiom => "axiom",
            TokenKind::Opaque => "opaque",
            TokenKind::Forall => "forall",
            TokenKind::Exists => "exists",
            TokenKind::Fun => "fun",
            TokenKind::Let => "let",
            TokenKind::Have => "have",
            TokenKind::Show => "show",
            TokenKind::Match => "match",
            TokenKind::Do => "do",
            TokenKind::From => "from",
            TokenKind::Return => "return",
            TokenKind::Instance => "instance",
            _ => return None,
        };
        let span = &token.span;
        (span.end.saturating_sub(span.start) == word.chars().count()).then_some(word)
    }

    // ------------------------------------------------------------- alias

    /// Parse `alias new := old` or `alias ⟨mp, mpr⟩ := old`; the caller has
    /// checked [`Parser::alias_follows_at`].
    pub(super) fn parse_alias(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.advance();
        let names = if self.consume(TokenKind::LAngle) {
            let mp = self.parse_alias_direction()?;
            self.expect(TokenKind::Comma)?;
            let mpr = self.parse_alias_direction()?;
            self.expect(TokenKind::RAngle)?;
            AliasNames::Iff { mp, mpr }
        } else {
            AliasNames::Single(self.parse_decl_name()?)
        };
        self.expect(TokenKind::Assign)?;
        let target = self.parse_decl_name()?;
        let end = self.prev_token_span();
        Ok(Located::new(
            Decl::Alias { names, target },
            start.merge(&end),
        ))
    }
    /// One name of the iff form: a name, or `_` for none.
    fn parse_alias_direction(&mut self) -> Result<Option<String>, ParseError> {
        if self.consume(TokenKind::Underscore) {
            Ok(None)
        } else {
            Ok(Some(self.parse_decl_name()?))
        }
    }

    /// Span of the most recently consumed token.
    fn prev_token_span(&self) -> Span {
        match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.clone(),
            None => self.current().span.clone(),
        }
    }
}
