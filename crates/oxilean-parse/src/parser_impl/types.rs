//! Auto-generated module
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use crate::ast_impl::*;
use crate::error_impl::ParseError;
use crate::notation_system::SyntaxEnv;
use crate::tokens::{StringPart, Token, TokenKind};

/// Parser state.
pub struct Parser {
    /// Token stream
    tokens: Vec<Token>,
    /// Current position
    pos: usize,
    /// Number of `example` declarations read so far (names them uniquely)
    example_count: usize,
    /// Column of the method name whose body is being parsed inside an
    /// `instance ... where` block (`None` outside such a block). A body ends
    /// at `name :=`, or at an identifier that starts a line at or left of
    /// this column (the next method, possibly written with binders)
    instance_method_col: Option<usize>,
    /// The syntax environment whose notation tables drive the term parser
    env: SyntaxEnv,
    /// The full ties between candidates (Lean would build a choice node;
    /// the parser keeps the first candidate)
    ambiguities: Vec<Ambiguity>,
    /// Whether the arrow `→` is disabled at this nesting level (in a match
    /// guard, where `→` ends the guard)
    no_arrow: bool,
    /// The precedence the current builtin leading form is parsed at (decides
    /// whether `Type` / `Sort` take a level)
    leading_prec: u32,
    /// Terms already parsed at a (position, precedence, context): Lean's
    /// parser cache. Longest match runs every candidate from the same place,
    /// so without it a chain of operators with several candidates each is
    /// parsed an exponential number of times.
    memo: std::collections::HashMap<pratt::MemoKey, pratt::MemoEntry>,
    /// The source text, when the parser was made from it: a notation command
    /// is cut from it, and the rest of the file is lexed again after a
    /// change of the environment (see [`Parser::from_source`]).
    source: Option<std::sync::Arc<str>>,
    /// The open scopes of the file (`namespace` / `section` components),
    /// innermost last.
    frames: Vec<scopes::Frame>,
    /// The id of the last frame opened.
    frame_serial: u64,
}
impl Parser {
    /// Create a new parser from tokens, with the core syntax environment.
    pub fn new(tokens: Vec<Token>) -> Self {
        Self::with_env(tokens, &SyntaxEnv::core())
    }
    /// Create a parser whose term syntax comes from `env`.
    pub fn with_env(tokens: Vec<Token>, env: &SyntaxEnv) -> Self {
        let tokens = if tokens.is_empty() {
            vec![Token::new(
                TokenKind::Eof,
                crate::tokens::Span::new(0, 0, 1, 1),
            )]
        } else {
            tokens
        };
        Self {
            tokens,
            pos: 0,
            example_count: 0,
            instance_method_col: None,
            env: env.clone(),
            ambiguities: Vec::new(),
            no_arrow: false,
            leading_prec: 0,
            memo: std::collections::HashMap::new(),
            source: None,
            frames: Vec::new(),
            frame_serial: 0,
        }
    }
    /// A parser over `tokens` that inherits this parser's environment.
    pub(super) fn sub_parser(&self, tokens: Vec<Token>) -> Parser {
        Parser::with_env(tokens, &self.env)
    }
    /// The syntax environment.
    pub fn env(&self) -> &SyntaxEnv {
        &self.env
    }
    /// The number of full ties between candidates so far (Lean's choice
    /// nodes).
    pub fn ambiguity_count(&self) -> usize {
        self.ambiguities.len()
    }
    /// The full ties between candidates in the parse that was kept, in the
    /// order they were resolved: where Lean would build a `choice` node,
    /// which candidate the parser kept and which ones tied with it.
    pub fn ambiguities(&self) -> &[Ambiguity] {
        &self.ambiguities
    }
    /// Get the current token.
    fn current(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or(&self.tokens[self.tokens.len() - 1])
    }
    /// Peek at the next token (one ahead of current).
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos + 1)
            .unwrap_or(&self.tokens[self.tokens.len() - 1])
    }
    /// Peek at the token two ahead of current.
    #[allow(dead_code)]
    fn peek2(&self) -> &Token {
        self.tokens
            .get(self.pos + 2)
            .unwrap_or(&self.tokens[self.tokens.len() - 1])
    }
    /// Check if we're at the end of input.
    /// Return `true` when the token stream is exhausted.
    pub fn is_eof(&self) -> bool {
        matches!(self.current().kind, TokenKind::Eof)
    }
    /// Advance past the current token and return it.
    ///
    /// Public so that callers that drive the parser declaration-by-declaration
    /// (e.g. the build executor) can skip past error positions.
    pub fn advance(&mut self) -> Token {
        let tok = self.current().clone();
        if !self.is_eof() {
            self.pos += 1;
        }
        tok
    }
    /// Expect a specific token kind; error if not found.
    fn expect(&mut self, kind: TokenKind) -> Result<Token, ParseError> {
        if self.current().kind == kind {
            Ok(self.advance())
        } else {
            Err(ParseError::unexpected(
                vec![format!("{}", kind)],
                self.current().kind.clone(),
                self.current().span.clone(),
            ))
        }
    }
    /// Check if current token matches a kind (no consume).
    fn check(&self, kind: &TokenKind) -> bool {
        &self.current().kind == kind
    }
    /// Consume a token if it matches, returning true on success.
    fn consume(&mut self, kind: TokenKind) -> bool {
        if self.check(&kind) {
            self.advance();
            true
        } else {
            false
        }
    }
    /// Check if the current token is an identifier matching the given string.
    fn check_ident(&self, name: &str) -> bool {
        matches!(& self.current().kind, TokenKind::Ident(s) if s == name)
    }
    /// Consume an identifier matching the given string.
    #[allow(dead_code)]
    fn consume_ident(&mut self, name: &str) -> bool {
        if self.check_ident(name) {
            self.advance();
            true
        } else {
            false
        }
    }
}
impl Parser {
    /// Parse a top-level declaration.
    pub fn parse_decl(&mut self) -> Result<Located<Decl>, ParseError> {
        // The term cache is keyed by token position: nothing before this
        // declaration is looked up again.
        self.memo.clear();
        let start = self.pos;
        let result = if self.check(&TokenKind::End) {
            self.parse_orphan_end()
        } else {
            self.parse_decl_here()
        };
        match result {
            Ok(decl) => {
                self.note_declared_namespaces(&decl.value);
                Ok(decl)
            }
            Err(e) => {
                self.recover_after_error(start);
                Err(e)
            }
        }
    }
    /// After a declaration that started at token `start` failed: stand on
    /// the last token before the next command (Lean's `consumeCommandError`
    /// skips to the next command token), so that a driver that skips the
    /// token of an error goes on with that command — in particular an `end`
    /// that closes the scopes of the failed block.
    fn recover_after_error(&mut self, start: usize) {
        let boundary = |p: &Parser, i: usize| {
            p.is_decl_start_at(i)
                || matches!(
                    p.token_at(i).kind,
                    TokenKind::End | TokenKind::Eof | TokenKind::DocComment(_)
                )
        };
        if boundary(self, self.pos + 1) {
            return;
        }
        if self.pos > start && boundary(self, self.pos) {
            self.pos -= 1;
            return;
        }
        if self.pos == start {
            self.pos += 1;
        }
        while !boundary(self, self.pos) {
            self.pos += 1;
        }
        self.pos = self.pos.saturating_sub(1).max(start);
    }
    /// The declaration or command at the current token.
    fn parse_decl_here(&mut self) -> Result<Located<Decl>, ParseError> {
        // A doc comment before a declaration or a notation command is part of
        // it in Lean (`declModifiers`, `docComment?` of `notation`); the AST
        // has no place for it, so it is read and dropped. Before a scope
        // command (`namespace`, `section`, `open`, …) it stays an error, as
        // in Lean.
        while matches!(self.current().kind, TokenKind::DocComment(_))
            && self.is_decl_start_at(self.pos + 1)
            && !matches!(
                self.token_at(self.pos + 1).kind,
                TokenKind::Namespace
                    | TokenKind::Section
                    | TokenKind::Open
                    | TokenKind::Import
                    | TokenKind::Export
                    | TokenKind::End
            )
        {
            self.advance();
        }
        let start = self.current().span.clone();
        if self.check(&TokenKind::At) && self.peek().kind == TokenKind::LBracket {
            return self.parse_attribute_decl();
        }
        if self.check(&TokenKind::Attribute) {
            return self.parse_attribute_keyword();
        }
        if self.at_contextual_decl_start() {
            return self.parse_contextual_decl();
        }
        match &self.current().kind {
            TokenKind::Axiom => self.parse_axiom(),
            TokenKind::Definition => self.parse_definition(),
            TokenKind::Opaque => self.parse_opaque(),
            TokenKind::Theorem | TokenKind::Lemma => self.parse_theorem(),
            TokenKind::Inductive => self.parse_inductive(),
            TokenKind::Import => self.parse_import(),
            TokenKind::Namespace => self.parse_namespace_block(),
            TokenKind::Structure | TokenKind::Class => self.parse_structure_or_class(),
            TokenKind::Instance => self.parse_instance(),
            TokenKind::Section => self.parse_section_block(),
            TokenKind::Variable
            | TokenKind::Variables
            | TokenKind::Parameter
            | TokenKind::Parameters => self.parse_variable(),
            TokenKind::Open => self.parse_open_command(),
            TokenKind::Hash => self.parse_hash_cmd(),
            _ => Err(ParseError::unexpected(
                vec!["declaration".to_string()],
                self.current().kind.clone(),
                start,
            )),
        }
    }
    /// Parse an axiom declaration: `axiom name.{u, v} binders : type`
    fn parse_axiom(&mut self) -> Result<Located<Decl>, ParseError> {
        self.parse_axiom_decl()
    }
    /// Parse a definition: `def name.{u} binders [: type] := value`
    fn parse_definition(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Definition)?;
        self.parse_definition_tail(start, vec![])
    }
    /// Parse a theorem or lemma: `theorem name.{u} binders : type := proof`
    fn parse_theorem(&mut self) -> Result<Located<Decl>, ParseError> {
        self.parse_theorem_decl()
    }
    /// Parse an import: `import Foo.Bar`
    fn parse_import(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Import)?;
        let mut path = vec![self.parse_ident()?];
        while self.consume(TokenKind::Dot) {
            path.push(self.parse_ident()?);
        }
        let end = self.current().span.clone();
        Ok(Located::new(Decl::Import { path }, start.merge(&end)))
    }
    /// Parse variable/parameter declarations: `variable (x : T)`
    fn parse_variable(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.advance();
        let binders = self.parse_binders()?;
        let end = self.current().span.clone();
        Ok(Located::new(Decl::Variable { binders }, start.merge(&end)))
    }
    /// Parse attribute prefix: `@[simp, ext] theorem ...`
    fn parse_attribute_decl(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::At)?;
        self.expect(TokenKind::LBracket)?;
        let mut attrs = Vec::new();
        attrs.push(self.parse_ident()?);
        while self.consume(TokenKind::Comma) {
            attrs.push(self.parse_ident()?);
        }
        self.expect(TokenKind::RBracket)?;
        let decl = self.parse_decl()?;
        let end = decl.span.clone();
        Ok(Located::new(
            Decl::Attribute {
                attrs,
                decl: Box::new(decl),
            },
            start.merge(&end),
        ))
    }
    /// Parse attribute keyword form: `attribute [simp] name`
    fn parse_attribute_keyword(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Attribute)?;
        self.expect(TokenKind::LBracket)?;
        let mut attrs = Vec::new();
        attrs.push(self.parse_ident()?);
        while self.consume(TokenKind::Comma) {
            attrs.push(self.parse_ident()?);
        }
        self.expect(TokenKind::RBracket)?;
        let name = self.parse_ident()?;
        let end_span = self.current().span.clone();
        let inner = Located::new(
            Decl::Axiom {
                name,
                univ_params: vec![],
                binders: vec![],
                ty: Located::new(SurfaceExpr::Hole, end_span.clone()),
                attrs: vec![],
            },
            end_span.clone(),
        );
        Ok(Located::new(
            Decl::Attribute {
                attrs,
                decl: Box::new(inner),
            },
            start.merge(&end_span),
        ))
    }
    /// Parse hash commands: `#check expr`, `#eval expr`, `#print name`
    fn parse_hash_cmd(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Hash)?;
        let cmd = self.parse_ident()?;
        let arg = self.parse_expr()?;
        let end = arg.span.clone();
        Ok(Located::new(Decl::HashCmd { cmd, arg }, start.merge(&end)))
    }
    /// Check if current token starts a declaration.
    fn is_decl_start(&self) -> bool {
        self.is_decl_start_at(self.pos)
    }
    /// Check if the token at index `i` starts a declaration.
    fn is_decl_start_at(&self, i: usize) -> bool {
        let (tok, next) = (self.token_at(i), self.token_at(i + 1));
        matches!(
            tok.kind,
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
                | TokenKind::Open
                | TokenKind::Attribute
                | TokenKind::Import
                | TokenKind::Export
                | TokenKind::Hash
        ) || (tok.kind == TokenKind::At && next.kind == TokenKind::LBracket)
            || self.contextual_decl_start_at(i)
    }
    /// Parse universe parameters: `{u, v}` - only when LBrace follows
    fn parse_univ_params(&mut self) -> Result<Vec<String>, ParseError> {
        if self.consume(TokenKind::LBrace) {
            let mut params = Vec::new();
            if let TokenKind::Ident(name) = &self.current().kind {
                params.push(name.clone());
                self.advance();
            }
            while self.consume(TokenKind::Comma) {
                if let TokenKind::Ident(name) = &self.current().kind {
                    params.push(name.clone());
                    self.advance();
                }
            }
            self.expect(TokenKind::RBrace)?;
            Ok(params)
        } else {
            Ok(Vec::new())
        }
    }
}
impl Parser {
    /// Parse an expression (entry point, lowest precedence).
    pub fn parse_expr(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        self.parse_expr_prec(0)
    }
    /// Check if current token is a stop token (ends expression parsing).
    fn is_stop_token(&self) -> bool {
        matches!(
            self.current().kind,
            TokenKind::RParen
                | TokenKind::RBrace
                | TokenKind::RBracket
                | TokenKind::RAngle
                | TokenKind::Comma
                | TokenKind::In
                | TokenKind::Bar
                | TokenKind::Semicolon
                | TokenKind::Then
                | TokenKind::Else
                | TokenKind::With
                | TokenKind::Where
                | TokenKind::End
                | TokenKind::From
                | TokenKind::By
                | TokenKind::Assign
        )
    }
}
impl Parser {
    /// Parse primary expression (atoms and compound forms).
    fn parse_primary(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        match &self.current().kind.clone() {
            // `calc` starts a chain when a term follows; otherwise it is
            // an ordinary name (`f calc`).
            TokenKind::Ident(name) if name == "calc" && self.calc_chain_follows() => {
                self.parse_calc()
            }
            TokenKind::Ident(name) => {
                let name = name.clone();
                self.advance();
                Ok(Located::new(SurfaceExpr::Var(name), start))
            }
            TokenKind::Nat(n) => {
                let n = *n;
                self.advance();
                Ok(Located::new(SurfaceExpr::Lit(Literal::Nat(n)), start))
            }
            TokenKind::String(s) => {
                let s = s.clone();
                self.advance();
                Ok(Located::new(SurfaceExpr::Lit(Literal::String(s)), start))
            }
            // Lean's `scientific` (`1.5`, `1e10`, `2.`) and `char` literals.
            TokenKind::Float(x) => {
                let x = *x;
                self.advance();
                Ok(Located::new(SurfaceExpr::Lit(Literal::Float(x)), start))
            }
            TokenKind::Char(c) => {
                let c = *c;
                self.advance();
                Ok(Located::new(SurfaceExpr::Lit(Literal::Char(c)), start))
            }
            TokenKind::Type => {
                self.advance();
                let level_follows = self.leading_prec <= crate::notation_system::prec::LEAD
                    && !self.at_contextual_decl_line_start();
                if let (TokenKind::Ident(u), true) = (&self.current().kind, level_follows) {
                    let u = u.clone();
                    let end = self.current().span.clone();
                    self.advance();
                    Ok(Located::new(
                        SurfaceExpr::Sort(SortKind::TypeU(u)),
                        start.merge(&end),
                    ))
                } else if let (TokenKind::Nat(n), true) = (&self.current().kind, level_follows) {
                    if *n > 0 {
                        let u = format!("{}", n);
                        let end = self.current().span.clone();
                        self.advance();
                        Ok(Located::new(
                            SurfaceExpr::Sort(SortKind::TypeU(u)),
                            start.merge(&end),
                        ))
                    } else {
                        Ok(Located::new(SurfaceExpr::Sort(SortKind::Type), start))
                    }
                } else {
                    Ok(Located::new(SurfaceExpr::Sort(SortKind::Type), start))
                }
            }
            TokenKind::Prop => {
                self.advance();
                Ok(Located::new(SurfaceExpr::Sort(SortKind::Prop), start))
            }
            TokenKind::Sort => {
                self.advance();
                let level_follows = self.leading_prec <= crate::notation_system::prec::LEAD
                    && !self.at_contextual_decl_line_start();
                if let (TokenKind::Ident(u), true) = (&self.current().kind, level_follows) {
                    let u = u.clone();
                    let end = self.current().span.clone();
                    self.advance();
                    Ok(Located::new(
                        SurfaceExpr::Sort(SortKind::SortU(u)),
                        start.merge(&end),
                    ))
                } else {
                    Ok(Located::new(SurfaceExpr::Sort(SortKind::Prop), start))
                }
            }
            TokenKind::Fun => self.parse_lambda(),
            TokenKind::Forall => self.parse_pi(),
            TokenKind::Exists => self.parse_exists(),
            TokenKind::Let => self.parse_let(),
            TokenKind::If => self.parse_if(),
            TokenKind::Match => self.parse_match(),
            TokenKind::Do => self.parse_do(),
            TokenKind::Have => self.parse_have(),
            TokenKind::Suffices => self.parse_suffices(),
            TokenKind::Show => self.parse_show(),
            TokenKind::Underscore => {
                self.advance();
                Ok(Located::new(SurfaceExpr::Hole, start))
            }
            TokenKind::Question => {
                self.advance();
                Ok(Located::new(SurfaceExpr::Hole, start))
            }
            TokenKind::LParen => self.parse_paren_or_tuple(),
            TokenKind::LBracket => self.parse_list_literal(),
            TokenKind::LAngle => self.parse_anonymous_ctor(),
            TokenKind::By => self.parse_by_tactic(),
            _ => Err(ParseError::unexpected(
                vec!["expression".to_string()],
                self.current().kind.clone(),
                start,
            )),
        }
    }
    /// Parse Pi type: `forall (x : T), body`
    fn parse_pi(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Forall)?;
        let binders = self.parse_binders()?;
        self.expect(TokenKind::Comma)?;
        let body = self.parse_expr()?;
        let end = body.span.clone();
        Ok(Located::new(
            SurfaceExpr::Pi(binders, Box::new(body)),
            start.merge(&end),
        ))
    }
    /// Parse existential quantifier: `∃ binders, body` → `Exists (fun binders => body)`
    fn parse_exists(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Exists)?;
        let binders = self.parse_binders()?;
        self.expect(TokenKind::Comma)?;
        let body = self.parse_expr()?;
        let end = body.span.clone();
        let span = start.merge(&end);
        let exists_var = Located::new(SurfaceExpr::Var("Exists".to_string()), span.clone());
        let lam = Located::new(SurfaceExpr::Lam(binders, Box::new(body)), span.clone());
        Ok(Located::new(
            SurfaceExpr::App(Box::new(exists_var), Box::new(lam)),
            span,
        ))
    }
    /// Parse if-then-else: `if cond then t else e`
    fn parse_if(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::If)?;
        let cond = self.parse_expr()?;
        self.expect(TokenKind::Then)?;
        let then_branch = self.parse_expr()?;
        self.expect(TokenKind::Else)?;
        let else_branch = self.parse_expr()?;
        let end = else_branch.span.clone();
        Ok(Located::new(
            SurfaceExpr::If(Box::new(cond), Box::new(then_branch), Box::new(else_branch)),
            start.merge(&end),
        ))
    }
    /// Parse suffices expression: `suffices h : T by tactic; body`
    fn parse_suffices(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Suffices)?;
        let name = self.parse_ident()?;
        self.expect(TokenKind::Colon)?;
        let ty = self.parse_expr()?;
        self.expect(TokenKind::By)?;
        let tactic = self.parse_expr()?;
        let end = tactic.span.clone();
        Ok(Located::new(
            SurfaceExpr::Suffices(name, Box::new(ty), Box::new(tactic)),
            start.merge(&end),
        ))
    }
    /// Parse show expression: `show T from expr`
    fn parse_show(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Show)?;
        let ty = self.parse_expr()?;
        self.expect(TokenKind::From)?;
        let proof = self.parse_expr()?;
        let end = proof.span.clone();
        Ok(Located::new(
            SurfaceExpr::Show(Box::new(ty), Box::new(proof)),
            start.merge(&end),
        ))
    }
    /// Parse parenthesized expression, tuple, or type annotation.
    ///
    /// `(e)` -- grouping
    /// `(e : T)` -- type annotation
    /// `(e, f, ...)` -- tuple
    fn parse_paren_or_tuple(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        if self.peek().kind == TokenKind::LeftArrow {
            return self.parse_nested_action();
        }
        let saved_no_arrow = std::mem::replace(&mut self.no_arrow, false);
        let result = self.parse_paren_or_tuple_inner();
        self.no_arrow = saved_no_arrow;
        result
    }
    fn parse_paren_or_tuple_inner(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::LParen)?;
        if self.consume(TokenKind::RParen) {
            return Ok(Located::new(SurfaceExpr::Tuple(vec![]), start));
        }
        let first = self.parse_expr()?;
        if self.consume(TokenKind::Colon) {
            let ty = self.parse_expr()?;
            let span = start.merge(&ty.span);
            self.expect(TokenKind::RParen)?;
            return Ok(Located::new(
                SurfaceExpr::Ann(Box::new(first), Box::new(ty)),
                span,
            ));
        }
        if self.consume(TokenKind::Comma) {
            let mut elems = vec![first];
            elems.push(self.parse_expr()?);
            while self.consume(TokenKind::Comma) {
                elems.push(self.parse_expr()?);
            }
            self.expect(TokenKind::RParen)?;
            let end = self.current().span.clone();
            return Ok(Located::new(SurfaceExpr::Tuple(elems), start.merge(&end)));
        }
        self.expect(TokenKind::RParen)?;
        Ok(first)
    }
    /// Parse list literal: `[e1, e2, ...]` or `[]`
    fn parse_list_literal(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::LBracket)?;
        let mut elems = Vec::new();
        if !self.check(&TokenKind::RBracket) {
            elems.push(self.parse_expr()?);
            while self.consume(TokenKind::Comma) {
                elems.push(self.parse_expr()?);
            }
        }
        self.expect(TokenKind::RBracket)?;
        let end = self.current().span.clone();
        Ok(Located::new(SurfaceExpr::ListLit(elems), start.merge(&end)))
    }
    /// Parse anonymous constructor: `(langle) a, b, c (rangle)`
    fn parse_anonymous_ctor(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::LAngle)?;
        let mut elems = Vec::new();
        if !self.check(&TokenKind::RAngle) {
            elems.push(self.parse_expr()?);
            while self.consume(TokenKind::Comma) {
                elems.push(self.parse_expr()?);
            }
        }
        self.expect(TokenKind::RAngle)?;
        let end = self.current().span.clone();
        Ok(Located::new(
            SurfaceExpr::AnonymousCtor(elems),
            start.merge(&end),
        ))
    }
}
impl Parser {
    /// Parse binders for lambda, forall, variable declarations: the binder
    /// parser of the whole grammar (see the `binders` module), e.g. `(x : T)`,
    /// `{x : T}`, `⦃x : T⦄` / `{{x : T}}`, `[C a]`, `[x : T]`, `x`, `_`.
    pub fn parse_binders(&mut self) -> Result<Vec<Binder>, ParseError> {
        self.parse_term_binders()
    }
    /// Parse a binder group inside delimiters: `x y : T` or `x : T, y : T`
    fn parse_binder_group(
        &mut self,
        binders: &mut Vec<Binder>,
        kind: BinderKind,
    ) -> Result<(), ParseError> {
        let mut names = Vec::new();
        loop {
            let name = if self.check(&TokenKind::Underscore) {
                self.advance();
                "_".to_string()
            } else if let TokenKind::Ident(_) = &self.current().kind {
                self.parse_binder_ident()?
            } else {
                break;
            };
            names.push(name);
            if self.check(&TokenKind::Colon) {
                break;
            }
            if self.check(&TokenKind::Comma) {
                break;
            }
        }
        if names.is_empty() {
            return Err(ParseError::unexpected(
                vec!["identifier".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ));
        }
        let ty = if self.consume(TokenKind::Colon) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        for name in names {
            binders.push(Binder {
                name,
                ty: ty.as_ref().map(|t| Box::new(t.clone())),
                info: kind.clone(),
            });
        }
        while self.consume(TokenKind::Comma) {
            let name = if self.check(&TokenKind::Underscore) {
                self.advance();
                "_".to_string()
            } else {
                self.parse_binder_ident()?
            };
            let more_ty = if self.consume(TokenKind::Colon) {
                Some(Box::new(self.parse_expr()?))
            } else {
                None
            };
            binders.push(Binder {
                name,
                ty: more_ty,
                info: kind.clone(),
            });
        }
        Ok(())
    }
}
impl Parser {
    /// Parse where clauses for definitions and theorems.
    #[allow(dead_code)]
    fn parse_where_clauses(&mut self) -> Result<Vec<WhereClause>, ParseError> {
        let mut clauses = Vec::new();
        if !self.check_ident("where") {
            return Ok(clauses);
        }
        self.advance();
        loop {
            if self.is_eof() || self.is_decl_start() {
                break;
            }
            let name = self.parse_ident()?;
            let params = self.parse_binders()?;
            let ty = if self.consume(TokenKind::Colon) {
                Some(self.parse_expr()?)
            } else {
                None
            };
            self.expect(TokenKind::Assign)?;
            let val = self.parse_expr()?;
            clauses.push(WhereClause {
                name,
                params,
                ty,
                val,
            });
            if !self.consume(TokenKind::Comma) {
                break;
            }
        }
        Ok(clauses)
    }
    /// Parse by-tactic expression: `by simp; ring`
    #[allow(dead_code)]
    fn parse_by_tactic(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::By)?;
        let mut tactics = Vec::new();
        loop {
            if self.is_eof() || self.is_stop_token() {
                break;
            }
            let tactic_name = self.parse_ident()?;
            let span = self.current().span.clone();
            tactics.push(Located::new(tactic_name, span));
            if !self.consume(TokenKind::Semicolon) {
                break;
            }
        }
        let end = self.current().span.clone();
        let block = Located::new(SurfaceExpr::ByTactic(tactics), start.merge(&end));
        // Lean's `by` block extends as far as the tactic sequence goes; until
        // tactic blocks are kept raw, the rest of the block is read as terms
        // following the tactic names (application and operators), as the
        // parser always did.
        self.parse_trailing(block, crate::notation_system::prec::MAX, 0)
    }
    /// Parse return expression (for do notation): `return e`
    #[allow(dead_code)]
    fn parse_return(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        if !self.check_ident("return") {
            return Err(ParseError::unexpected(
                vec!["return".to_string()],
                self.current().kind.clone(),
                start,
            ));
        }
        self.advance();
        let val = self.parse_expr()?;
        let end = val.span.clone();
        Ok(Located::new(
            SurfaceExpr::Return(Box::new(val)),
            start.merge(&end),
        ))
    }
    /// Parse range expression: `a..b`, `..b`, `a..`
    #[allow(dead_code)]
    fn parse_range(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        let start_expr = if self.check(&TokenKind::Dot) && self.peek().kind == TokenKind::Dot {
            None
        } else {
            Some(Box::new(self.parse_expr()?))
        };
        if !self.check(&TokenKind::Dot) || self.peek().kind != TokenKind::Dot {
            return Err(ParseError::unexpected(
                vec!["..".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ));
        }
        self.advance();
        self.advance();
        let end_expr = if self.is_stop_token() {
            None
        } else {
            Some(Box::new(self.parse_expr()?))
        };
        let end = self.current().span.clone();
        Ok(Located::new(
            SurfaceExpr::Range(start_expr, end_expr),
            start.merge(&end),
        ))
    }
    /// Parse string interpolation: `s!"hello {name}"`
    #[allow(dead_code)]
    fn parse_string_interp(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        if let TokenKind::String(s) = &self.current().kind {
            let s = s.clone();
            self.advance();
            let part = StringPart::Literal(s);
            let end = self.current().span.clone();
            Ok(Located::new(
                SurfaceExpr::StringInterp(vec![part]),
                start.merge(&end),
            ))
        } else {
            Err(ParseError::unexpected(
                vec!["string".to_string()],
                self.current().kind.clone(),
                start,
            ))
        }
    }
    /// Parse implicit argument application
    #[allow(dead_code)]
    fn parse_implicit_app(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        let mut expr = self.parse_primary()?;
        loop {
            if self.check(&TokenKind::LBrace) {
                self.advance();
                let arg = self.parse_expr()?;
                self.expect(TokenKind::RBrace)?;
                let span = start.merge(&arg.span);
                expr = Located::new(SurfaceExpr::App(Box::new(expr), Box::new(arg)), span);
            } else {
                break;
            }
        }
        Ok(expr)
    }
    /// Parse constructor with named fields: `{ field := value, ... }`
    #[allow(dead_code)]
    fn parse_named_ctor(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::LBrace)?;
        let mut fields = Vec::new();
        if !self.check(&TokenKind::RBrace) {
            loop {
                let field_name = self.parse_ident()?;
                self.expect(TokenKind::Assign)?;
                let field_val = self.parse_expr()?;
                fields.push((field_name, field_val));
                if !self.consume(TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(TokenKind::RBrace)?;
        let end = self.current().span.clone();
        let mut result = Located::new(SurfaceExpr::Hole, start.clone());
        for (field_name, field_val) in fields {
            result = Located::new(
                SurfaceExpr::NamedArg(Box::new(result), field_name, Box::new(field_val)),
                start.merge(&end),
            );
        }
        Ok(result)
    }
    /// Attempt error recovery by synchronizing to the next safe token
    #[allow(dead_code)]
    fn synchronize(&mut self) {
        while !self.is_eof() {
            match &self.current().kind {
                TokenKind::Semicolon | TokenKind::Comma | TokenKind::End => {
                    self.advance();
                    break;
                }
                TokenKind::Axiom
                | TokenKind::Definition
                | TokenKind::Theorem
                | TokenKind::Lemma => break,
                _ => {
                    self.advance();
                }
            }
        }
    }
    /// Parse optional type annotation after an expression
    #[allow(dead_code)]
    fn parse_optional_type_ann(&mut self) -> Result<Option<Located<SurfaceExpr>>, ParseError> {
        if self.consume(TokenKind::Colon) {
            Ok(Some(self.parse_expr()?))
        } else {
            Ok(None)
        }
    }
    /// Parse an identifier.
    fn parse_ident(&mut self) -> Result<String, ParseError> {
        if let TokenKind::Ident(name) = &self.current().kind {
            let name = name.clone();
            self.advance();
            Ok(name)
        } else {
            Err(ParseError::unexpected(
                vec!["identifier".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ))
        }
    }
}
mod binders;
#[cfg(test)]
mod calc_tests;
#[cfg(test)]
mod contextual_ident_tests;
mod decl_blocks;
#[cfg(test)]
mod decl_blocks_tests;
mod decl_forms;
#[cfg(test)]
mod decl_forms_tests;
mod notation_cmd;
#[cfg(test)]
mod notation_cmd_tests;
mod pratt;
#[cfg(test)]
mod review_fix_tests;
pub use pratt::Ambiguity;
mod scopes;
mod signatures;
#[cfg(test)]
mod signatures_tests;
mod term_forms;
#[cfg(test)]
mod term_forms_tests;
