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
    /// The column of the first field of the last `instance … where` read (Lean's
    /// `sepByIndent` saves its position there): a term after its last field continues only
    /// right of it (`checkColGt` of an argument)
    where_fields_col: Option<usize>,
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
    /// Lean's saved position (`withPosition`): the column (1-based, in characters) that the
    /// layout checks of tactic blocks compare with (`checkColGt` of `by` and of application
    /// arguments, `checkColGe` / `checkColEq` of a tactic sequence). Set to the first column of
    /// the command by [`Parser::parse_decl`] and to the column of the tactics by an indented
    /// tactic sequence; `None` inside brackets (`withoutPosition`) and outside a command, where
    /// every column check passes.
    position: Option<usize>,
    /// Inside a tactic block: an application argument must start in a column past
    /// [`Parser::position`] (Lean's `checkColGt` in `argument`), a `<;>` ends a term, and Lean's
    /// reserved words (`at`, `using`, `generalizing`) start no term. Outside tactic blocks the
    /// term parser keeps its own rules.
    tactic_args: bool,
    /// Outside tactic blocks: an application argument must still start in a column past
    /// [`Parser::position`] (Lean's `checkColGt` in `argument`), for the term forms whose
    /// layout this parser follows (the steps of `calc`, Lean's `calcSteps`).
    arg_col_gt: bool,
    /// Inside an alternative of `first` or of a tactic's `with` alternatives: a `|` at the top
    /// level ends the arguments of a tactic.
    bar_ends_tactic: bool,
    /// Character offset to byte offset of [`Parser::source`] (one entry per character, then the
    /// length), built at the first tactic block that needs it.
    byte_index: std::cell::OnceCell<Vec<usize>>,
    /// Set by a command parser that failed and already stands on the last token of the
    /// command (a command OxiLean does not read, see `lean_commands`): [`Parser::parse_decl`]
    /// then skips its own recovery.
    positioned_after_error: bool,
    /// The scope commands are separate commands (see [`Parser::set_flat_scopes`]).
    flat_scopes: bool,
    /// The scope command the last [`Parser::parse_command`] read, when it read one.
    scope_event: Option<ScopeEvent>,
}
/// The lexer's message for a block comment that never ends.
pub const UNTERMINATED_COMMENT: &str = "unterminated comment";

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
            where_fields_col: None,
            env: env.clone(),
            ambiguities: Vec::new(),
            no_arrow: false,
            leading_prec: 0,
            memo: std::collections::HashMap::new(),
            source: None,
            frames: Vec::new(),
            frame_serial: 0,
            position: None,
            tactic_args: false,
            arg_col_gt: false,
            bar_ends_tactic: false,
            byte_index: std::cell::OnceCell::new(),
            positioned_after_error: false,
            flat_scopes: false,
            scope_event: None,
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
        matches!(self.current().kind, TokenKind::Eof) || self.at_unterminated_comment()
    }
    /// At the error token of a block comment that never ends (it runs to the end of the
    /// input): nothing after it can be read, so it ends the input like `Eof` (Lean's
    /// whitespace parser fails there with "unterminated comment"; the frontend reports it at
    /// the end of the input, where Lean does).
    pub fn at_unterminated_comment(&self) -> bool {
        matches!(&self.current().kind, TokenKind::Error(msg) if msg == UNTERMINATED_COMMENT)
    }
    /// The name the command at the current token declares, as written, with its span (`fib`
    /// for `def fib …`, also after a doc comment, attributes and modifiers), read off the tokens
    /// without parsing the command; `None` for a command that declares no name. The frontend
    /// calls it before [`Parser::parse_decl`], to know the name of a command that then fails to
    /// parse (a later use of that name is the use of a declaration OxiLean did not read, not an
    /// unknown identifier).
    pub fn peek_declared_name(&self) -> Option<(String, crate::tokens::Span)> {
        self.declared_name_at(self.pos)
    }
    /// [`Parser::peek_declared_name`] for the command at token index `i`.
    pub(super) fn declared_name_at(&self, i: usize) -> Option<(String, crate::tokens::Span)> {
        let mut i = i;
        loop {
            match &self.token_at(i).kind {
                TokenKind::DocComment(_) => i += 1,
                TokenKind::At if self.token_at(i + 1).kind == TokenKind::LBracket => {
                    let mut depth = 0usize;
                    loop {
                        match &self.token_at(i).kind {
                            TokenKind::LBracket => depth += 1,
                            TokenKind::RBracket => {
                                depth = depth.saturating_sub(1);
                                if depth == 0 {
                                    i += 1;
                                    break;
                                }
                            }
                            TokenKind::Eof => return None,
                            _ => {}
                        }
                        i += 1;
                    }
                }
                TokenKind::Ident(s) if decl_forms::DECL_MODIFIERS.contains(&s.as_str()) => i += 1,
                TokenKind::Definition
                | TokenKind::Theorem
                | TokenKind::Lemma
                | TokenKind::Axiom
                | TokenKind::Opaque
                | TokenKind::Inductive
                | TokenKind::Structure
                | TokenKind::Class
                | TokenKind::Instance => break,
                TokenKind::Ident(s) if s == "abbrev" => break,
                _ => return None,
            }
        }
        // The whole dotted name, as `parse_decl_name` reads it (`T.toNat`, not `T`): a gap
        // noted under its first component would be taken for the declaration of that name.
        let first = self.token_at(i + 1);
        let TokenKind::Ident(n) = &first.kind else {
            return None;
        };
        let mut name = n.clone();
        let mut j = i + 2;
        while self.token_at(j).kind == TokenKind::Dot && self.name_component_at(j + 1) {
            name.push('.');
            match (&self.token_at(j + 1).kind, self.word_keyword_at(j + 1)) {
                (TokenKind::Ident(part), _) => name.push_str(part),
                (_, Some(word)) => name.push_str(word),
                _ => break,
            }
            j += 2;
        }
        Some((name, first.span.clone()))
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
    ///
    /// The command is parsed under Lean's `withPosition`: the layout checks of its tactic blocks
    /// and application arguments compare with the column of its first token — its doc comment,
    /// its first attribute or modifier, or the prefix command of `open … in` — whatever the
    /// declaration keyword's column is.
    pub fn parse_decl(&mut self) -> Result<Located<Decl>, ParseError> {
        // The term cache is keyed by token position: nothing before this
        // declaration is looked up again.
        self.memo.clear();
        let start = self.pos;
        // Lean parses every top-level command under `withPosition` (`Lean/Parser/Module.lean`,
        // `topLevelCommandParserFn`): the layout checks of the command's tactic blocks compare
        // with its first column. Nothing inside the command saves a new position before its
        // body: `declModifiers` (doc comment, attributes, `private`, …) is a plain sequence, and
        // the trailing `in` of `open … in cmd` parses `cmd` with `commandParser`, without
        // `withPosition` (see [`Parser::parse_inner_command`]).
        let layout = LayoutState {
            position: Some(self.current().span.column),
            tactic_args: false,
            arg_col_gt: false,
            bar_ends_tactic: false,
        };
        let result = self.with_layout(layout, |p| {
            if p.check(&TokenKind::End) {
                p.parse_orphan_end()
            } else {
                p.parse_decl_here()
            }
        });
        match result {
            Ok(mut decl) => {
                // A declaration read up to a token with which Lean's grammar goes on is a
                // command that did not parse (see `lean_continuations`).
                if let Some(err) = self.lean_continues_after(start, &decl) {
                    self.recover_after_error(self.pos);
                    return Err(err);
                }
                self.end_at_last_token(start, &mut decl);
                self.note_declared_namespaces(&decl.value);
                Ok(decl)
            }
            Err(e) => {
                if std::mem::take(&mut self.positioned_after_error) {
                    return Err(e);
                }
                // An error inside the declaration at a token of Lean's table that OxiLean does
                // not read names the token (an error where no command starts keeps Lean's
                // "expected command" reading, see `unexpected_command_token`).
                let at_start = self.token_at(start).span.start == e.span.start;
                let e = if at_start {
                    Self::literal_error(e)
                } else {
                    let e = Self::literal_error(self.name_unread_token(e));
                    self.decl_id_recovery_position(self.lean_error_position(e))
                };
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
                || p.unread_command_at(i)
                || matches!(
                    p.token_at(i).kind,
                    TokenKind::End | TokenKind::Eof | TokenKind::DocComment(_)
                )
        };
        // The error at a command's first token (a doc comment before `theorem` included): the
        // next command starts there. At the end of the input the parser stays there (a block
        // still open at the end is no error a driver skips).
        if self.pos > start && !self.is_eof() && boundary(self, self.pos) {
            self.pos -= 1;
            return;
        }
        if boundary(self, self.pos + 1) {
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
    /// The command ends where its last token ends (Lean's command range), not at the token after
    /// it: the sub-parsers merge spans with the token they stand on when they return, which after
    /// a closing `)`, `⟩`, `]` or `}` is already the next command's first token.
    fn end_at_last_token(&self, start: usize, decl: &mut Located<Decl>) {
        if self.pos > start {
            if let Some(last) = self.tokens.get(self.pos - 1) {
                if last.span.end >= decl.span.start {
                    decl.span.end = last.span.end;
                }
            }
        }
    }
    /// A command that is part of the command being parsed: the declaration after the attributes
    /// of `@[…] decl`, and the command after `open … in`. Lean parses both with the saved
    /// position of the enclosing command (`declModifiers` and the trailing `in` parser save
    /// none), so their tactic blocks keep the layout of the command's first column. A
    /// declaration whose attribute stands left of its keyword (`@[simp] theorem t := by` with
    /// the tactics on the lines below, indented past the `@`) keeps its tactics.
    pub(super) fn parse_inner_command(&mut self) -> Result<Located<Decl>, ParseError> {
        if crate::tactic_parser::faults::active(
            crate::tactic_parser::faults::Fault::InnerCommandOwnPosition,
        ) {
            return self.parse_decl();
        }
        let start = self.pos;
        let mut decl = self.parse_decl_here()?;
        self.end_at_last_token(start, &mut decl);
        self.note_declared_namespaces(&decl.value);
        Ok(decl)
    }
    /// The declaration or command at the current token.
    fn parse_decl_here(&mut self) -> Result<Located<Decl>, ParseError> {
        let command_start = self.current().span.clone();
        let decl = self.parse_decl_body()?;
        let span = command_start.merge(&decl.span);
        Ok(Located::new(decl.value, span))
    }
    /// A modifier keyword of `declModifiers` before a declaration keyword (or before another
    /// modifier).
    fn at_decl_modifier(&self) -> bool {
        matches!(&self.current().kind, TokenKind::Ident(s) if decl_forms::DECL_MODIFIERS.contains(&s.as_str()))
            && self.is_decl_start_at(self.pos + 1)
    }
    /// [`Parser::parse_decl_here`] after its first token: doc comments, modifiers, the
    /// command.
    fn parse_decl_body(&mut self) -> Result<Located<Decl>, ParseError> {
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
        // The modifiers of `declModifiers` (`private`, `protected`, `noncomputable`, …): the
        // AST has no place for them either; they are read and dropped, and the command's
        // range starts at the first of them (or at its doc comment), as Lean's does.
        while self.at_decl_modifier() {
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
            TokenKind::Ident(w) if w == "universe" => self.parse_universe(),
            TokenKind::Ident(w) if w == "include" || w == "omit" => self.parse_include_omit(),
            _ if self.unread_command_at(self.pos) => Err(self.unread_command()),
            _ => Err(self.unexpected_command_token(start)),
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
        let end = self.last_span();
        Ok(Located::new(Decl::Import { path }, start.merge(&end)))
    }
    /// Parse variable/parameter declarations: `variable (x : T) {α : Type} [Inhabited α]`.
    ///
    /// Lean's `variable` (`Lean/Parser/Command.lean`): `"variable" >> many1 (ppSpace >>
    /// checkColGt >> Term.bracketedBinder)`. Only bracketed binders are read, each in a column
    /// past the command's saved position: a bare word after them (`example`, `noncomputable`,
    /// `abbrev`, `infixl`, …) is the next command, never a further binder.
    fn parse_variable(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.advance();
        let mut binders = Vec::new();
        while self.at_variable_binder() {
            self.parse_binder_bracket_group(&mut binders)?;
        }
        if binders.is_empty() {
            return Err(ParseError::unexpected(
                vec![
                    "'('".to_string(),
                    "'['".to_string(),
                    "'{'".to_string(),
                    "'⦃'".to_string(),
                ],
                self.current().kind.clone(),
                self.current().span.clone(),
            ));
        }
        let end = self.last_span();
        Ok(Located::new(Decl::Variable { binders }, start.merge(&end)))
    }
    /// A bracketed binder of `variable` starts here: an opening bracket in a column past the
    /// command's saved position (`checkColGt`).
    fn at_variable_binder(&self) -> bool {
        matches!(
            self.current().kind,
            TokenKind::LParen | TokenKind::LBrace | TokenKind::LStrictBrace | TokenKind::LBracket
        ) && self
            .position
            .is_none_or(|col| self.current().span.column > col)
    }
    /// Parse attribute prefix: `@[simp, ext] theorem ...`
    fn parse_attribute_decl(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::At)?;
        self.expect(TokenKind::LBracket)?;
        let attrs = self.parse_attr_instances(false)?;
        let decl = self.parse_inner_command()?;
        let end = decl.span.clone();
        Ok(Located::new(
            Decl::Attribute {
                attrs,
                decl: Box::new(decl),
            },
            start.merge(&end),
        ))
    }
    /// The `attribute` command (`Lean/Parser/Command.lean`): `"attribute " >> "[" >>
    /// withoutPosition (sepBy1 (eraseAttr <|> Term.attrInstance) ", ") >> "]" >>
    /// many1 (ppSpace >> ident)`, with `eraseAttr := "-" >> rawIdent`. It names declarations that exist; it
    /// declares none.
    fn parse_attribute_keyword(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Attribute)?;
        self.expect(TokenKind::LBracket)?;
        let attrs = self.parse_attr_instances(true)?;
        let mut names = Vec::new();
        // `many1 ident`: an identifier (not a word that starts a command) after `]`, on any line.
        while matches!(self.current().kind, TokenKind::Ident(_))
            && !self.is_decl_start()
            && !self.at_lean_command_keyword()
        {
            let span = self.current().span.clone();
            let name = self.parse_dotted_name()?;
            let span = span.merge(&self.last_span());
            names.push(Located::new(name, span));
        }
        if names.is_empty() {
            return Err(ParseError::unexpected(
                vec!["identifier".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ));
        }
        let end = self.last_span();
        Ok(Located::new(
            Decl::AttributeCommand { attrs, names },
            start.merge(&end),
        ))
    }
    /// The attribute instances of `@[…]` / `attribute […]` after the `[`, up to and including the
    /// `]` (Lean's `sepBy1 attrInstance ", "` inside `withoutPosition`, `Lean/Parser/Term.lean`
    /// `attributes`). An instance is `attrKind attr`: an optional `scoped` or `local`, the
    /// attribute's name (an identifier or a keyword such as `instance`, `macro`, `class`), and
    /// the attribute's own arguments (`simp ←`, `simp high`, `deprecated "…" (since := "…")`,
    /// `to_additive (attr := simp) foo`), which run to the next `,` or `]` outside brackets.
    /// The AST keeps the names only.
    /// `erase`: the `attribute` command, whose list also takes `eraseAttr` (`-simp`).
    fn parse_attr_instances(&mut self, erase: bool) -> Result<Vec<String>, ParseError> {
        let mut attrs = Vec::new();
        loop {
            // `eraseAttr := "-" >> rawIdent`, in the list of the `attribute` command only.
            if erase
                && self.check(&TokenKind::Minus)
                && matches!(self.peek().kind, TokenKind::Ident(_))
                && self.peek().span.start == self.current().span.end
            {
                self.advance();
                let name = self.parse_ident()?;
                attrs.push(format!("-{name}"));
                if self.consume(TokenKind::Comma) {
                    continue;
                }
                self.expect(TokenKind::RBracket)?;
                return Ok(attrs);
            }
            if (self.check_ident("scoped") || self.check_ident("local"))
                && !matches!(self.peek().kind, TokenKind::Comma | TokenKind::RBracket)
            {
                self.advance();
            }
            let name = match &self.current().kind {
                TokenKind::Ident(s) => s.clone(),
                TokenKind::Comma
                | TokenKind::RBracket
                | TokenKind::Eof
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::LAngle
                | TokenKind::Error(_) => {
                    return Err(ParseError::unexpected(
                        vec!["attribute".to_string()],
                        self.current().kind.clone(),
                        self.current().span.clone(),
                    ))
                }
                other => format!("{other}"),
            };
            self.advance();
            attrs.push(name);
            // The attribute's arguments, up to the `,` or `]` that closes it.
            let mut depth = 0usize;
            loop {
                match &self.current().kind {
                    TokenKind::Eof | TokenKind::Error(_) => {
                        return Err(ParseError::unexpected(
                            vec!["]".to_string()],
                            self.current().kind.clone(),
                            self.current().span.clone(),
                        ))
                    }
                    TokenKind::Comma | TokenKind::RBracket if depth == 0 => break,
                    TokenKind::LParen
                    | TokenKind::LBracket
                    | TokenKind::LBrace
                    | TokenKind::LAngle => depth += 1,
                    TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::RBrace
                    | TokenKind::RAngle => depth = depth.saturating_sub(1),
                    _ => {}
                }
                self.advance();
            }
            if self.consume(TokenKind::Comma) {
                continue;
            }
            self.expect(TokenKind::RBracket)?;
            return Ok(attrs);
        }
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
        ) || (tok.kind == TokenKind::At && next.kind == TokenKind::LBracket)
            // Lean's `#check`, `#eval`, … are one token each: a `#` starts a command only with
            // the word touching it (a lone `#`, as after an unterminated raw string `r#"…`, is
            // no command start).
            || (tok.kind == TokenKind::Hash
                && next.span.start == tok.span.end
                && self
                    .token_text(next)
                    .chars()
                    .next()
                    .is_some_and(crate::lexer::read::is_id_first))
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
                } else if let (TokenKind::Nat(n), true) = (&self.current().kind, level_follows) {
                    // `Sort n` for a numeral level (`Sort 0` is `Prop`), as `Type n` above; it
                    // was read as `Prop` applied to `n` (round 3, `r3f_universes`).
                    let n = *n;
                    let end = self.current().span.clone();
                    self.advance();
                    let kind = if n == 0 {
                        SortKind::Prop
                    } else {
                        SortKind::SortU(format!("{n}"))
                    };
                    Ok(Located::new(SurfaceExpr::Sort(kind), start.merge(&end)))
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
            TokenKind::LParen => match self.sigma_type_follows() {
                Some(combinator) => self.parse_sigma_type(combinator),
                None => self.parse_paren_or_tuple(),
            },
            TokenKind::Symbol(_) => match self.sigma_combinator() {
                Some(combinator) => self.parse_sigma(combinator),
                None => Err(ParseError::unexpected(
                    vec!["expression".to_string()],
                    self.current().kind.clone(),
                    start,
                )),
            },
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
        if self.binder_predicate_follows() {
            return self.parse_binder_predicate(start, quantifiers::Quantifier::Forall);
        }
        let binders = self.parse_binders_opt_type()?;
        self.expect(TokenKind::Comma)?;
        let body = self.parse_expr()?;
        let end = body.span.clone();
        Ok(Located::new(
            SurfaceExpr::Pi(binders, Box::new(body)),
            start.merge(&end),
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
    /// Parse a term-mode `suffices`: `suffices h : T by tacs` or `suffices h : T from e` (without
    /// `h :` the hypothesis is `this`), then the body after `;` or on the next line.
    ///
    /// Lean: `withPosition("suffices " sufficesDecl) optSemicolon term` with `sufficesDecl :=
    /// (atomic(binderIdent " : ") <|> hygieneInfo) term showRhs` (`Lean/Parser/Term.lean`): the
    /// application arguments and the layout checks of the `by` block compare with the column of
    /// `suffices`. Lean expands `suffices h : T from e; b` to `have h : T := b; e`
    /// (`expandSuffices`, `Lean/Elab/BuiltinNotation.lean`), and so does this parser: the result
    /// is a [`SurfaceExpr::Have`] whose proof is the body and whose own body is what follows
    /// `from` (or the `by` block).
    fn parse_suffices(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Suffices)?;
        let named = matches!(
            self.current().kind,
            TokenKind::Ident(_) | TokenKind::Underscore
        ) && self.peek().kind == TokenKind::Colon;
        let name = if !named {
            "this".to_string()
        } else if self.consume(TokenKind::Underscore) {
            "_".to_string()
        } else {
            self.parse_ident()?
        };
        if named {
            self.expect(TokenKind::Colon)?;
        }
        let (ty, rhs) = self.with_local_position(&start, |p| {
            let ty = p.parse_expr()?;
            let rhs = p.parse_show_rhs()?;
            Ok((ty, rhs))
        })?;
        self.local_body_separator(LocalKeyword::Have)?;
        let body = self.parse_expr()?;
        let span = start.merge(&body.span);
        Ok(Located::new(
            SurfaceExpr::Have(name, Box::new(ty), Box::new(body), Box::new(rhs)),
            span,
        ))
    }
    /// Parse show expression: `show T from e` or `show T by tacs`.
    fn parse_show(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Show)?;
        let ty = self.parse_expr()?;
        let proof = self.parse_show_rhs()?;
        let end = proof.span.clone();
        Ok(Located::new(
            SurfaceExpr::Show(Box::new(ty), Box::new(proof)),
            start.merge(&end),
        ))
    }
    /// Lean's `showRhs := fromTerm <|> byTactic'`: `from e` gives `e`; `by tacs` gives the
    /// tactic block (`byTactic'` reads `tacticSeqIndentGt`, as `by` does).
    fn parse_show_rhs(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        if self.check(&TokenKind::By) {
            return self.parse_by_tactic();
        }
        self.expect(TokenKind::From)?;
        self.parse_expr()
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
        // Lean: `(` `withoutPosition(…)` `)`.
        let result = self.without_position(|p| p.parse_paren_or_tuple_inner());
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
            let end = self.last_span();
            return Ok(Located::new(SurfaceExpr::Tuple(elems), start.merge(&end)));
        }
        self.expect(TokenKind::RParen)?;
        Ok(first)
    }
    /// Parse list literal: `[e1, e2, ...]` or `[]`
    fn parse_list_literal(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        // Lean: `"[" withoutPosition(term,*,?) "]"`.
        self.without_position(|p| p.parse_list_literal_inner())
    }
    fn parse_list_literal_inner(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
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
        let end = self.last_span();
        Ok(Located::new(SurfaceExpr::ListLit(elems), start.merge(&end)))
    }
    /// Parse anonymous constructor: `(langle) a, b, c (rangle)`
    fn parse_anonymous_ctor(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
        // Lean: `"⟨" withoutPosition(…) "⟩"`.
        self.without_position(|p| p.parse_anonymous_ctor_inner())
    }
    fn parse_anonymous_ctor_inner(&mut self) -> Result<Located<SurfaceExpr>, ParseError> {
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
        let end = self.last_span();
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
        let end = self.last_span();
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
            let end = self.last_span();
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
        let end = self.last_span();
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
#[cfg(test)]
mod decl_heads_tests;
mod do_block;
mod lean_commands;
pub use lean_commands::CommandStart;
#[cfg(test)]
mod lean_commands_tests;
mod lean_continuations;
#[cfg(test)]
mod lean_continuations_tests;
mod lean_tokens;
mod notation_cmd;
#[cfg(test)]
mod notation_cmd_tests;
mod pratt;
mod quantifiers;
#[cfg(test)]
mod quantifiers_tests;
#[cfg(test)]
mod review_fix_tests;
#[cfg(test)]
mod unfinished_seq_tests;
pub use pratt::Ambiguity;
mod scopes;
pub use scopes::{ParsedCommand, ScopeEvent};
mod signatures;
mod tactic_block;
#[cfg(test)]
mod tactic_block_tests;
mod tactic_call;
pub(crate) use tactic_block::{spell_token, LayoutState};
#[cfg(test)]
mod signatures_tests;
mod term_forms;
#[cfg(test)]
mod term_forms_tests;
