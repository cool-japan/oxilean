//! Scope commands of a file: `namespace`, `section`, `end` and `open`, with
//! Lean's model of scopes (`Lean/Elab/BuiltinCommand.lean`,
//! `Lean/Elab/Open.lean`).
//!
//! * `namespace a.b` opens one scope per component (`addScopes`); `section
//!   a.b` likewise, and an anonymous `section` one scope. Each scope is a
//!   [`Frame`] here and a level of the [`SyntaxEnv`](crate::SyntaxEnv).
//! * `end h` closes as many scopes as `h` has components (one without a
//!   name), after checking the name against the innermost scopes as Lean's
//!   `elabEnd` does; a wrong name is an error and closes nothing.
//! * The scope state follows these commands, not the success of the
//!   enclosing block: when a declaration inside a `namespace` fails, the
//!   block returns the error with its scopes still open, and the matching
//!   `end`, read later at the top level, closes them. So notations scoped or
//!   local to the block are inactive after its `end` either way.
//! * `open` resolves each namespace as Lean's `resolveNamespace` does
//!   ([`SyntaxEnv::resolve_namespace`](crate::SyntaxEnv::resolve_namespace)).
//!   `open A B` and `open A hiding x` activate the scoped notations of what
//!   they resolve to and are remembered for later resolution; `open scoped
//!   A B` only activates; `open A (x y)` and `open A renaming x → y` activate
//!   nothing. `open … in cmd` lasts for the one command (Lean's macro:
//!   `section open … cmd end`).
//!
//! The token table can change with the scope (a scoped or local notation's
//! atoms): the rest of the file is lexed again when, and only when, the set
//! of active tokens changed.

use super::Parser;
use crate::ast_impl::{Decl, Located, OpenExtra};
use crate::error_impl::ParseError;
use crate::notation_system::SyntaxEnv;
use crate::tokens::{Span, TokenKind};

/// Which command opened a scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrameKind {
    Namespace,
    Section,
}

/// One open scope (one component of a `namespace` or `section` name).
#[derive(Clone, Debug)]
pub(super) struct Frame {
    /// Unique within the parser: a block finds out by it which of its scopes
    /// an `end` closed.
    id: u64,
    /// The component of the name (`""` for an anonymous section).
    header: String,
}

/// A scope command read by [`Parser::parse_command`] (see [`Parser::set_flat_scopes`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScopeEvent {
    /// `namespace a.b` (`namespace: true`) or `section [a.b]`: one scope per component of the
    /// name, outermost first (an anonymous section: one scope named `""`).
    Open {
        /// Opened by `namespace` (else `section`).
        namespace: bool,
        /// The components of the name.
        headers: Vec<String>,
    },
    /// `end [a.b]`: closes as many scopes as the name has components (one without a name).
    Close {
        /// The number of scopes closed.
        count: usize,
    },
}

/// One command of the file, as [`Parser::parse_command`] reads it.
#[derive(Clone, Debug, PartialEq)]
pub enum ParsedCommand {
    /// A declaration or any other command.
    Decl(Box<Located<Decl>>),
    /// A scope command, with its span.
    Scope(ScopeEvent, Span),
}

/// The declarations of one scope of a block being parsed.
struct Segment {
    id: u64,
    header: String,
    decls: Vec<Located<Decl>>,
}

impl Parser {
    /// Apply `change` to the environment, then lex the rest of the file
    /// again if the set of active tokens changed (the term cache is cleared
    /// in any case: the notation tables may have changed).
    pub(super) fn change_env(&mut self, change: impl FnOnce(&mut SyntaxEnv)) {
        let before = self.env.tokens();
        change(&mut self.env);
        self.memo.clear();
        if self.env.tokens() != before {
            self.relex_from(self.pos);
        }
    }

    /// Open the scopes of a `namespace` or `section` named `name` (empty: an
    /// anonymous section) and return their frame ids.
    fn open_frames(&mut self, kind: FrameKind, name: &str) -> Vec<(u64, String)> {
        let headers: Vec<String> = if name.is_empty() {
            vec![String::new()]
        } else {
            name.split('.').map(str::to_string).collect()
        };
        let count = headers.len();
        self.change_env(|env| match kind {
            FrameKind::Namespace => env.enter_namespace(name),
            FrameKind::Section => {
                for _ in 0..count {
                    env.push_scope();
                }
            }
        });
        let mut out = Vec::with_capacity(count);
        for header in headers {
            self.frame_serial += 1;
            let id = self.frame_serial;
            self.frames.push(Frame {
                id,
                header: header.clone(),
            });
            out.push((id, header));
        }
        out
    }

    /// Read `namespace`, `section` and `end` as separate commands, as Lean does
    /// (`Lean/Parser/Command.lean`: `«namespace»`, `«section»`, `«end»` are commands of their
    /// own, and `end` may be left out at the end of the file): [`Parser::parse_command`] returns
    /// each as a [`ScopeEvent`]. A command inside a scope that does not parse is then one error
    /// among the commands of the scope; the commands before and after it keep their scope. Off
    /// by default: [`Parser::parse_decl`] returns a block as one node holding its commands, and
    /// the block fails with the first error inside it.
    pub fn set_flat_scopes(&mut self, on: bool) {
        self.flat_scopes = on;
    }

    /// The next command of the file: [`Parser::parse_decl`], with the scope commands returned
    /// as [`ParsedCommand::Scope`] when [`Parser::set_flat_scopes`] is on. On an error the
    /// parser stands as after [`Parser::parse_decl`].
    pub fn parse_command(&mut self) -> Result<ParsedCommand, ParseError> {
        self.scope_event = None;
        let result = self.parse_decl();
        let event = self.scope_event.take();
        let decl = result?;
        Ok(match event {
            Some(event) => ParsedCommand::Scope(event, decl.span),
            None => ParsedCommand::Decl(Box::new(decl)),
        })
    }

    /// The scope a `namespace` / `section` command opens, read as a command of its own (flat
    /// scopes): the frames are opened, the event is recorded for [`Parser::parse_command`], and
    /// the command's node holds no commands.
    fn open_flat_scope(
        &mut self,
        kind: FrameKind,
        name: &str,
        start: Span,
    ) -> Result<Located<Decl>, ParseError> {
        let headers = self
            .open_frames(kind, name)
            .into_iter()
            .map(|(_, header)| header)
            .collect();
        self.scope_event = Some(ScopeEvent::Open {
            namespace: kind == FrameKind::Namespace,
            headers,
        });
        let span = start.merge(&self.last_token_span());
        Ok(Located::new(
            block_decl(kind, name.to_string(), Vec::new()),
            span,
        ))
    }

    /// `namespace a.b … end a.b` (also closed as `end b` … `end a`).
    pub(super) fn parse_namespace_block(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.expect(TokenKind::Namespace)?;
        let name = self.parse_dotted_name()?;
        if self.flat_scopes {
            return self.open_flat_scope(FrameKind::Namespace, &name, start);
        }
        self.parse_scope_block(FrameKind::Namespace, &name, start)
    }

    /// `section [a.b] … end [a.b]`.
    pub(super) fn parse_section_block(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let section_line = self.current().span.line;
        self.expect(TokenKind::Section)?;
        // Lean's sections may be anonymous: `section` … `end`.
        let name = match self.current().kind {
            TokenKind::Ident(_) if self.current().span.line == section_line => {
                self.parse_dotted_name()?
            }
            _ => String::new(),
        };
        if self.flat_scopes {
            return self.open_flat_scope(FrameKind::Section, &name, start);
        }
        self.parse_scope_block(FrameKind::Section, &name, start)
    }

    /// The body of a block: declarations until `end`s have closed every
    /// scope the block opened. On an error the block's scopes stay open (see
    /// the module documentation).
    fn parse_scope_block(
        &mut self,
        kind: FrameKind,
        name: &str,
        start: Span,
    ) -> Result<Located<Decl>, ParseError> {
        let mut segments: Vec<Segment> = self
            .open_frames(kind, name)
            .into_iter()
            .map(|(id, header)| Segment {
                id,
                header,
                decls: Vec::new(),
            })
            .collect();
        loop {
            if self.is_eof() {
                return Err(self.fail_here("`end`"));
            }
            if self.check(&TokenKind::End) {
                self.close_at_end()?;
            } else {
                let decl = self.parse_decl()?;
                if let Some(seg) = segments.last_mut() {
                    seg.decls.push(decl);
                }
            }
            // Fold the segments whose scopes are closed now: `namespace a.b`
            // closed at once is one node named `a.b`; closed as `end b` …
            // `end a` it is `a` holding `b`.
            let mut closed: Option<(String, Vec<Located<Decl>>)> = None;
            while let Some(seg) = segments.last() {
                if self.frames.iter().any(|f| f.id == seg.id) {
                    break;
                }
                let Some(seg) = segments.pop() else {
                    break;
                };
                closed = Some(match closed {
                    None => (seg.header, seg.decls),
                    Some((inner_name, inner_decls)) if seg.decls.is_empty() => {
                        (format!("{}.{}", seg.header, inner_name), inner_decls)
                    }
                    Some((inner_name, inner_decls)) => {
                        let span = start.merge(&self.last_token_span());
                        let mut decls = seg.decls;
                        decls.push(Located::new(
                            block_decl(kind, inner_name, inner_decls),
                            span,
                        ));
                        (seg.header, decls)
                    }
                });
            }
            if let Some((node_name, node_decls)) = closed {
                let span = start.merge(&self.last_token_span());
                let node = Located::new(block_decl(kind, node_name, node_decls), span);
                match segments.last_mut() {
                    Some(seg) => seg.decls.push(node),
                    None => return Ok(node),
                }
            }
        }
    }

    /// The span of the token before the current one.
    fn last_token_span(&self) -> Span {
        match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(tok) => tok.span.clone(),
            None => self.current().span.clone(),
        }
    }

    /// `end [name]` at the current token: close the scopes it names (Lean's
    /// `elabEnd`). On an error nothing is closed, and the parser stands on
    /// the last token of the command.
    pub(super) fn close_at_end(&mut self) -> Result<(), ParseError> {
        let end_tok = self.current().clone();
        self.expect(TokenKind::End)?;
        // The name must follow on the same line or further right
        // (`checkColGt`): a name in the first column starts the next command.
        let header = match &self.current().kind {
            TokenKind::Ident(_)
                if self.current().span.line == end_tok.span.line
                    || self.current().span.column > end_tok.span.column =>
            {
                Some(self.parse_dotted_name()?)
            }
            _ => None,
        };
        let fail = |parser: &mut Parser, msg: String| {
            parser.pos = parser.pos.saturating_sub(1);
            Err(crate::error_impl::other_error(msg, end_tok.span.clone()))
        };
        let size = header.as_ref().map_or(1, |h| h.split('.').count());
        if size > self.frames.len() {
            return fail(self, "invalid 'end', insufficient scopes".to_string());
        }
        let innermost = &self.frames[self.frames.len() - size..];
        match &header {
            None => {
                if let Some(frame) = innermost.last() {
                    if !frame.header.is_empty() {
                        return fail(
                            self,
                            format!("invalid 'end', name is missing (expected {})", frame.header),
                        );
                    }
                }
            }
            Some(h) => {
                let names: Vec<&str> = innermost.iter().map(|f| f.header.as_str()).collect();
                if names.join(".") != *h {
                    return fail(
                        self,
                        format!(
                            "invalid 'end', name mismatch (expected {})",
                            names.join(".")
                        ),
                    );
                }
            }
        }
        let keep = self.frames.len() - size;
        self.frames.truncate(keep);
        self.change_env(|env| env.exit_scopes(size));
        Ok(())
    }

    /// An `end` read by [`Parser::parse_decl`] outside any block being
    /// parsed: it closes scopes whose block failed earlier, then the next
    /// declaration is read.
    pub(super) fn parse_orphan_end(&mut self) -> Result<Located<Decl>, ParseError> {
        if self.flat_scopes {
            // `end` is a command of its own; with no scope open it is Lean's "invalid 'end',
            // insufficient scopes" (`close_at_end`).
            let start = self.current().span.clone();
            let before = self.frames.len();
            self.close_at_end()?;
            self.scope_event = Some(ScopeEvent::Close {
                count: before - self.frames.len(),
            });
            let span = start.merge(&self.last_token_span());
            return Ok(Located::new(
                Decl::SectionDecl {
                    name: String::new(),
                    decls: Vec::new(),
                },
                span,
            ));
        }
        if self.frames.is_empty() {
            return Err(ParseError::unexpected(
                vec!["declaration".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            ));
        }
        self.close_at_end()?;
        self.parse_decl()
    }

    /// `open …` (Lean's `openDecl`), optionally `open … in cmd`.
    pub(super) fn parse_open_command(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let open_col = start.column;
        let open_line = start.line;
        self.expect(TokenKind::Open)?;
        // An identifier continues the command on its line or further right
        // (`colGt`).
        let continues = |p: &Parser| {
            matches!(p.current().kind, TokenKind::Ident(_))
                && (p.current().span.line == open_line || p.current().span.column > open_col)
        };
        let mut extra = OpenExtra::default();
        let mut names = Vec::new();
        if self.check_ident("scoped") && matches!(self.peek().kind, TokenKind::Ident(_)) {
            self.advance();
            extra.scoped = true;
        }
        let first = self.parse_dotted_name()?;
        if !extra.scoped {
            if self.check(&TokenKind::LParen) {
                self.advance();
                while !self.check(&TokenKind::RParen) && !self.is_eof() {
                    names.push(self.parse_ident()?);
                }
                self.expect(TokenKind::RParen)?;
                if names.is_empty() {
                    return Err(self.fail_here("identifier"));
                }
            } else if self.check_ident("hiding") {
                self.advance();
                while continues(self) {
                    extra.hiding.push(self.parse_ident()?);
                }
                if extra.hiding.is_empty() {
                    return Err(self.fail_here("identifier"));
                }
            } else if self.check_ident("renaming") {
                self.advance();
                loop {
                    let from = self.parse_ident()?;
                    let arrow = matches!(self.current().kind, TokenKind::Arrow)
                        || matches!(&self.current().kind, TokenKind::Symbol(s) if s == "->");
                    if !arrow {
                        return Err(self.fail_here("\u{2192}"));
                    }
                    self.advance();
                    let to = self.parse_ident()?;
                    extra.renaming.push((from, to));
                    if !self.consume(TokenKind::Comma) {
                        break;
                    }
                }
            }
        }
        let plain = names.is_empty() && extra.hiding.is_empty() && extra.renaming.is_empty();
        if plain {
            while continues(self) && !self.check_ident("hiding") && !self.check_ident("renaming") {
                let more = self.parse_dotted_name()?;
                extra
                    .more
                    .push(more.split('.').map(str::to_string).collect());
            }
        }
        let end = self.last_token_span();
        let decl = Located::new(
            Decl::Open {
                path: first.split('.').map(str::to_string).collect(),
                names,
                extra,
            },
            start.merge(&end),
        );
        if self.check(&TokenKind::In) {
            // `open … in cmd` = `section open … cmd end`.
            self.advance();
            self.change_env(SyntaxEnv::push_scope);
            if let Err(e) = self.apply_open(&decl.value) {
                self.change_env(SyntaxEnv::pop_scope);
                return Err(e);
            }
            // Lean's trailing `in` parses the command with the saved position of `open`.
            let inner = self.parse_inner_command();
            self.change_env(SyntaxEnv::pop_scope);
            let inner = inner?;
            let span = start.merge(&inner.span);
            return Ok(Located::new(
                Decl::SectionDecl {
                    name: String::new(),
                    decls: vec![decl, inner],
                },
                span,
            ));
        }
        self.apply_open(&decl.value)?;
        Ok(decl)
    }

    /// The effect of an `open` on the environment (Lean's `elabOpenDecl`;
    /// each namespace is resolved after the ones before it are opened).
    fn apply_open(&mut self, decl: &Decl) -> Result<(), ParseError> {
        let Decl::Open { path, names, extra } = decl else {
            return Ok(());
        };
        if !names.is_empty() || !extra.renaming.is_empty() {
            // `open A (x y)` and `open A renaming x → y` bring names into
            // scope; they activate no scoped notation.
            return Ok(());
        }
        let ids: Vec<String> = std::iter::once(path.join("."))
            .chain(extra.more.iter().map(|p| p.join(".")))
            .collect();
        let span = self.last_token_span();
        let mut result = Ok(());
        self.change_env(|env| {
            for id in &ids {
                let mut resolved = env.resolve_namespace(id);
                if resolved.is_empty() {
                    // Not known to exist here: it may come from an import,
                    // which the parser does not see. Lean resolves it
                    // against the imports; the parser takes it as written.
                    resolved.push(id.clone());
                }
                if !extra.hiding.is_empty() && resolved.len() > 1 {
                    // `resolveUniqueNamespace`.
                    result = Err(crate::error_impl::other_error(
                        format!(
                            "ambiguous namespace `{id}`, possible interpretations: {resolved:?}"
                        ),
                        span.clone(),
                    ));
                    return;
                }
                for ns in resolved {
                    if extra.scoped {
                        env.activate(&ns);
                    } else {
                        env.open_namespace(&ns, &extra.hiding);
                    }
                }
            }
        });
        result
    }

    /// Record the namespaces a declaration creates (Lean registers every
    /// prefix of a declared name; a type's own name is a namespace through
    /// its constructors or projections).
    pub(super) fn note_declared_namespaces(&mut self, decl: &Decl) {
        let current = self.env.current_namespace().to_string();
        let qualify = |name: &str| {
            if current.is_empty() {
                name.to_string()
            } else {
                format!("{current}.{name}")
            }
        };
        let prefix_of = |full: String| full.rfind('.').map(|i| full[..i].to_string());
        let names: Vec<String> = match decl {
            Decl::Axiom { name, .. }
            | Decl::Definition { name, .. }
            | Decl::Theorem { name, .. } => prefix_of(qualify(name)).into_iter().collect(),
            Decl::Inductive { name, .. }
            | Decl::Structure { name, .. }
            | Decl::ClassDecl { name, .. } => vec![qualify(name)],
            Decl::Import { .. }
            | Decl::Namespace { .. }
            | Decl::InstanceDecl { .. }
            | Decl::SectionDecl { .. }
            | Decl::Variable { .. }
            | Decl::Open { .. }
            | Decl::Attribute { .. }
            | Decl::HashCmd { .. }
            | Decl::Mutual { .. }
            | Decl::Derive { .. }
            | Decl::NotationDecl { .. }
            | Decl::Universe { .. }
            | Decl::ClassAbbrev { .. }
            | Decl::AttributeCommand { .. }
            | Decl::Include { .. }
            | Decl::Alias { .. } => Vec::new(),
        };
        for name in names {
            self.env.register_namespace(&name);
        }
    }
}

/// The node of a closed block.
fn block_decl(kind: FrameKind, name: String, decls: Vec<Located<Decl>>) -> Decl {
    match kind {
        FrameKind::Namespace => Decl::Namespace { name, decls },
        FrameKind::Section => Decl::SectionDecl { name, decls },
    }
}
