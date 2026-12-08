//! Lean 4 declaration commands beyond `theorem` / `def` / `axiom`:
//! `abbrev`, `opaque`, `example` and the full `instance` grammar.
//!
//! `abbrev` and `example` (and `alias`, see `decl_blocks`) are *contextual*
//! keywords: the lexer keeps them as identifiers, and they only start a
//! declaration when they sit in declaration position and the tokens that
//! follow fit the command (`abbrev <ident>`; `example` followed by binders
//! — bracket groups and bare names — up to a `:` or `:=`). Everywhere else
//! (binder names, declaration names, expression atoms) they stay plain
//! identifiers.
//!
//! The signatures themselves (names, `.{u}`, binders, types) are read by
//! the parsers every declaration shares (see `signatures`).

use super::*;
use crate::tokens::Span;

/// The modifier keywords of Lean's `declModifiers` (`visibility`, `protected`,
/// `noncomputable`, `unsafe`, `partial` / `nonrec`), written before a declaration keyword.
pub(super) const DECL_MODIFIERS: &[&str] = &[
    "private",
    "protected",
    "noncomputable",
    "unsafe",
    "partial",
    "nonrec",
];

impl Parser {
    /// Check whether the current token is `abbrev`, `example` or `alias`
    /// used as a declaration keyword (judged by the tokens that follow it).
    pub(super) fn at_contextual_decl_start(&self) -> bool {
        self.contextual_decl_start_at(self.pos)
    }
    /// Like [`Parser::at_contextual_decl_start`], for the token at index `i`.
    pub(super) fn contextual_decl_start_at(&self, i: usize) -> bool {
        match &self.token_at(i).kind {
            TokenKind::Ident(s) if s == "abbrev" => {
                matches!(self.token_at(i + 1).kind, TokenKind::Ident(_))
            }
            TokenKind::Ident(s) if s == "example" => self.signature_follows_at(i + 1),
            TokenKind::Ident(s) if s == "alias" => self.alias_follows_at(i + 1),
            TokenKind::Ident(s) if s == "set_option" => self.set_option_in_at(i),
            // Lean's `declModifiers`: a modifier keyword before a declaration (or before
            // another modifier) starts the command.
            TokenKind::Ident(s) if DECL_MODIFIERS.contains(&s.as_str()) => {
                self.is_decl_start_at(i + 1)
            }
            TokenKind::Ident(_) => self.notation_command_at(i),
            _ => false,
        }
    }
    /// Like [`Parser::at_contextual_decl_start`], but additionally requires
    /// the keyword to be the first token of its source line.
    ///
    /// Used where an expression could otherwise swallow the keyword as an
    /// application argument (`def a := f` followed by `example : T := v` on
    /// the next line). A same-line use such as `f example` keeps parsing as
    /// an application.
    pub(super) fn at_contextual_decl_line_start(&self) -> bool {
        self.at_contextual_decl_start() && self.current_starts_line()
    }
    /// Check whether the current token is the first token on its line.
    fn current_starts_line(&self) -> bool {
        match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.line < self.current().span.line,
            None => true,
        }
    }
    /// Check whether the current token starts the next method of an
    /// `instance ... where` block that is being parsed: either `name :=`, or
    /// an identifier that is the first token of its line and does not sit to
    /// the right of the current method name (so a method written with
    /// binders, `name x y := e`, is not swallowed as application arguments).
    pub(super) fn at_instance_method_start(&self) -> bool {
        match self.instance_method_col {
            Some(col) => {
                matches!(self.current().kind, TokenKind::Ident(_))
                    && (self.peek().kind == TokenKind::Assign
                        || (self.current_starts_line() && self.current().span.column <= col))
            }
            None => false,
        }
    }
    /// Span of the most recently consumed token (or the current one at the
    /// start of input).
    fn prev_span(&self) -> Span {
        match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.clone(),
            None => self.current().span.clone(),
        }
    }
    /// Parse a contextual declaration (`abbrev`, `example` or `alias`); the
    /// caller has checked [`Parser::at_contextual_decl_start`].
    pub(super) fn parse_contextual_decl(&mut self) -> Result<Located<Decl>, ParseError> {
        if self.notation_command_at(self.pos) {
            self.parse_notation_command()
        } else if self.check_ident("set_option") {
            self.parse_set_option_in()
        } else if self.check_ident("abbrev") {
            self.parse_abbrev()
        } else if self.check_ident("alias") {
            self.parse_alias()
        } else {
            self.parse_example()
        }
    }
    /// Whether `set_option name value in` starts at token `i` (Lean's `set_option` command,
    /// `"set_option " >> identWithPartialTrailingDot >> ppSpace >> optionValue`, followed by the
    /// trailing `in` parser of commands). A `set_option` without `in` is no declaration head.
    /// Inside a tactic sequence `set_option … in tacs` is a tactic: there it starts a command
    /// only left of the sequence's column, where the sequence has ended anyway.
    fn set_option_in_at(&self, i: usize) -> bool {
        let in_sequence = self.tactic_args
            && self
                .position
                .is_none_or(|col| self.token_at(i).span.column >= col);
        let Some(value) = self.option_name_end_at(i + 1) else {
            return false;
        };
        !in_sequence
            && matches!(
                self.token_at(value).kind,
                TokenKind::Ident(_) | TokenKind::Nat(_) | TokenKind::String(_)
            )
            && self.token_at(value + 1).kind == TokenKind::In
    }
    /// The index after the option name that starts at token `i` (`pp.all`: an identifier and
    /// the `.name` parts touching it, Lean's `identWithPartialTrailingDot`), if one starts
    /// there.
    fn option_name_end_at(&self, i: usize) -> Option<usize> {
        if !matches!(self.token_at(i).kind, TokenKind::Ident(_)) {
            return None;
        }
        let mut j = i + 1;
        while self.token_at(j).kind == TokenKind::Dot
            && self.token_at(j).span.start == self.token_at(j - 1).span.end
            && matches!(self.token_at(j + 1).kind, TokenKind::Ident(_))
            && self.token_at(j + 1).span.start == self.token_at(j).span.end
        {
            j += 2;
        }
        Some(j)
    }
    /// `set_option name value in cmd`: Lean's trailing `in` parses `cmd` with the saved position
    /// of the `set_option` (see [`Parser::parse_inner_command`]) and elaborates it with the
    /// option set, in a scope of its own. OxiLean's elaborator reads no option: the result is
    /// that scope (an anonymous section) holding the command.
    fn parse_set_option_in(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.advance();
        match self.option_name_end_at(self.pos) {
            Some(end) => self.pos = end,
            None => {
                self.parse_ident()?;
            }
        }
        self.advance();
        self.expect(TokenKind::In)?;
        let inner = self.parse_inner_command()?;
        let span = start.merge(&inner.span);
        Ok(Located::new(
            Decl::SectionDecl {
                name: String::new(),
                decls: vec![inner],
            },
            span,
        ))
    }
    /// Parse the part of a definition after its keyword:
    /// `name[.{u, v}] binders [: type] := value`, shared by `def` and
    /// `abbrev`. The keyword is the token just consumed.
    pub(super) fn parse_definition_tail(
        &mut self,
        start: Span,
        attrs: Vec<AttributeKind>,
    ) -> Result<Located<Decl>, ParseError> {
        let indent = self.line_indent_at(self.pos.saturating_sub(1));
        let name = self.parse_decl_name()?;
        let sig = self.parse_signature_rest(indent, true, false)?;
        self.expect(TokenKind::Assign)?;
        let val = self.parse_expr()?;
        let end = val.span.clone();
        Ok(Located::new(
            Decl::Definition {
                name,
                univ_params: sig.univ_params,
                binders: sig.binders,
                ty: sig.ty,
                val,
                where_clauses: vec![],
                attrs,
            },
            start.merge(&end),
        ))
    }
    /// Parse `abbrev name[.{u}] binders [: type] := value`: a reducible
    /// definition.
    fn parse_abbrev(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.advance();
        self.parse_definition_tail(start, vec![AttributeKind::Reducible])
    }
    /// Parse `example binders [: type] := value`.
    ///
    /// An example has no name in the source. It becomes a `Definition`
    /// marked with `AttributeKind::Custom(EXAMPLE_ATTR)` and named
    /// `_example_<n>`, where n counts the examples this parser has read, so
    /// that several examples in one file never clash when elaborated.
    fn parse_example(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let indent = self.line_indent_at(self.pos);
        self.advance();
        self.example_count += 1;
        let name = format!("{}{}", EXAMPLE_NAME_PREFIX, self.example_count);
        let sig = self.parse_signature_rest(indent, false, false)?;
        self.expect(TokenKind::Assign)?;
        let val = self.parse_expr()?;
        let end = val.span.clone();
        Ok(Located::new(
            Decl::Definition {
                name,
                univ_params: vec![],
                binders: sig.binders,
                ty: sig.ty,
                val,
                where_clauses: vec![],
                attrs: vec![AttributeKind::Custom(EXAMPLE_ATTR.to_string())],
            },
            start.merge(&end),
        ))
    }
    /// Parse `opaque name[.{u}] binders : type [:= value]`.
    ///
    /// Without a value the result is an `Axiom`, with one a `Definition`;
    /// both carry `AttributeKind::Custom(OPAQUE_ATTR)`.
    pub(super) fn parse_opaque(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let indent = self.line_indent_at(self.pos);
        self.expect(TokenKind::Opaque)?;
        let name = self.parse_decl_name()?;
        let sig = self.parse_signature_rest(indent, true, true)?;
        let ty = self.required_type(sig.ty)?;
        let attrs = vec![AttributeKind::Custom(OPAQUE_ATTR.to_string())];
        if self.consume(TokenKind::Assign) {
            let val = self.parse_expr()?;
            let end = val.span.clone();
            Ok(Located::new(
                Decl::Definition {
                    name,
                    univ_params: sig.univ_params,
                    binders: sig.binders,
                    ty: Some(ty),
                    val,
                    where_clauses: vec![],
                    attrs,
                },
                start.merge(&end),
            ))
        } else {
            let end = ty.span.clone();
            Ok(Located::new(
                Decl::Axiom {
                    name,
                    univ_params: sig.univ_params,
                    binders: sig.binders,
                    ty,
                    attrs,
                },
                start.merge(&end),
            ))
        }
    }
    /// Parse an instance:
    /// `instance [(priority := p)] [name[.{u, v}]] binders : type [:= value | where m := e ...]`.
    ///
    /// An identifier right after the keyword (and the priority) is the
    /// instance's name, as in Lean 4, when what follows it can follow a
    /// name: `:`, a dot, a binder group or a bare binder.
    pub(super) fn parse_instance(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let indent = self.line_indent_at(self.pos);
        self.expect(TokenKind::Instance)?;
        let priority = if self.check(&TokenKind::LParen)
            && matches!(&self.peek().kind, TokenKind::Ident(s) if s == "priority")
            && self.peek2().kind == TokenKind::Assign
        {
            self.advance();
            self.advance();
            self.advance();
            let prio = self.parse_expr()?;
            self.expect(TokenKind::RParen)?;
            Some(Box::new(prio))
        } else {
            None
        };
        let name = match &self.current().kind {
            TokenKind::Ident(_) if self.after_decl_name_at(self.pos + 1) => {
                Some(self.parse_decl_name()?)
            }
            _ if self.keyword_led_name_at(self.pos) => Some(self.parse_decl_name()?),
            _ => None,
        };
        let sig = self.parse_signature_rest(indent, name.is_some(), true)?;
        let ty = self.required_type(sig.ty)?;
        let class_name = instance_class_name(&ty.value);
        let mut val = None;
        let mut defs = Vec::new();
        if self.consume(TokenKind::Assign) {
            val = Some(self.parse_expr()?);
        } else if self.consume(TokenKind::Where) {
            let saved = self.instance_method_col;
            let methods = self.parse_instance_methods(indent);
            self.instance_method_col = saved;
            defs = methods?;
        }
        let end = self.prev_span();
        Ok(Located::new(
            Decl::InstanceDecl {
                name,
                univ_params: sig.univ_params,
                binders: sig.binders,
                priority,
                class_name,
                ty,
                val,
                defs,
            },
            start.merge(&end),
        ))
    }
    /// Parse the fields of an `instance ... where` block (Lean's `whereStructInst`:
    /// `"where" sepByIndent structInstField "; "`, a field `name binders* (: T)? := e` or
    /// `name binders* (: T)? | alt …`): a field with binders is `fun binders => e`, one with
    /// alternatives `fun | alt …`, one with a type `(e : T)`. `indent`: the column of the
    /// instance's line; a field without `:=` right after its name stands to its right. A later
    /// field follows a `;` or starts a line in the column of the first field.
    fn parse_instance_methods(
        &mut self,
        indent: usize,
    ) -> Result<Vec<(String, Located<SurfaceExpr>)>, ParseError> {
        let mut defs = Vec::new();
        // The column of the first field (`withPosition`) and whether a `;` ended the field
        // before.
        let mut first_col: Option<usize> = None;
        let mut after_semicolon = false;
        while !self.is_eof() && !self.check(&TokenKind::End) && !self.is_decl_start() {
            if !matches!(self.current().kind, TokenKind::Ident(_)) {
                break;
            }
            // A later field follows a `;`, or starts a line in the column of the first one
            // (`checkColEq >> checkLinebreakBefore`).
            // Every later field stands in that column or right of it (`checkColGe`).
            if let Some(col) = first_col {
                let column = self.current().span.column;
                let placed = if after_semicolon {
                    column >= col
                } else {
                    self.linebreak_before() && column == col
                };
                if !placed {
                    break;
                }
            }
            let plain = self.peek().kind == TokenKind::Assign;
            if !plain
                && (self.current().span.column <= indent
                    || self.lean_command_word_at(self.pos).is_some())
            {
                break;
            }
            let start = self.current().span.clone();
            first_col.get_or_insert(start.column);
            self.instance_method_col = Some(start.column);
            let method_name = self.parse_ident()?;
            let binders = if matches!(
                self.current().kind,
                TokenKind::Assign | TokenKind::Bar | TokenKind::Colon
            ) {
                Vec::new()
            } else {
                self.parse_term_binders()?
            };
            let ty = if self.consume(TokenKind::Colon) {
                Some(self.parse_expr()?)
            } else {
                None
            };
            let mut body = if self.check(&TokenKind::Bar) {
                self.parse_alternatives_fun(&start)?
            } else {
                self.expect(TokenKind::Assign)?;
                self.parse_expr()?
            };
            if let Some(ty) = ty {
                let span = body.span.merge(&ty.span);
                body = Located::new(SurfaceExpr::Ann(Box::new(body), Box::new(ty)), span);
            }
            if !binders.is_empty() {
                let span = start.merge(&body.span);
                body = Located::new(SurfaceExpr::Lam(binders, Box::new(body)), span);
            }
            defs.push((method_name, body));
            after_semicolon = self.consume(TokenKind::Semicolon);
        }
        self.where_fields_col = first_col;
        Ok(defs)
    }
}

/// Head constant of an instance type: strip leading Pi/`forall` binders and
/// application arguments, then return the name (dotted for a projection
/// chain such as `Module.Free`), or `"_"` when the head is not a name.
pub(super) fn instance_class_name(ty: &SurfaceExpr) -> String {
    let mut expr = ty;
    loop {
        match expr {
            SurfaceExpr::Pi(_, body) => expr = &body.value,
            SurfaceExpr::App(fun, _) => expr = &fun.value,
            other => return dotted_name(other).unwrap_or_else(|| "_".to_string()),
        }
    }
}

/// Render `Var` / `Proj` chains (`A.B.C`) as a dotted name.
fn dotted_name(expr: &SurfaceExpr) -> Option<String> {
    match expr {
        SurfaceExpr::Var(name) => Some(name.clone()),
        SurfaceExpr::Proj(base, field) => {
            dotted_name(&base.value).map(|prefix| format!("{}.{}", prefix, field))
        }
        _ => None,
    }
}
