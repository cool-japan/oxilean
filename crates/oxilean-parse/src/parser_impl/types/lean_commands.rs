//! The words with which a command of Lean starts, and the commands OxiLean's parser does not
//! read yet.
//!
//! Every word that starts a command of Lean (`mutual`, `deriving`, `universe`, `include`,
//! `macro_rules`, `syntax`, `set_option`, …) is a keyword of Lean: Lean's tokenizer never reads
//! it as an identifier, so it is never an application argument, and the term before it ends
//! there (`theorem t … := hp` followed by `mutual` on the next line is the theorem `t := hp`
//! and the command `mutual`). The words are listed in `lean_commands.tsv`, derived from the
//! grammar dump of Lean v4.37.0-rc1 in `oxilean-syntax` (the leading parsers of the category
//! `command` that a file without imports has: Lean's builtin parsers and the syntax declared in
//! `Init`), and pinned by the tests.
//!
//! A command OxiLean's parser does not read is the named outcome "OxiLean's parser does not
//! read the command `X` yet" at its first word, and the parser goes on after the whole command:
//! after the matching `end` of a `mutual` block (Lean's `mutual`: `"mutual" >> many1 (notSymbol
//! "end" >> commandParser) >> "end"`), else at the next command.

use super::*;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The table of Lean's command words (see the module documentation).
const LEAN_COMMANDS: &str = include_str!("lean_commands.tsv");

/// What a word does at the start of a command of Lean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CommandWord {
    /// It starts a command (`mutual`, `universe`, `def`, …).
    Command,
    /// It is written before a command: a modifier of `declModifiers` (`private`,
    /// `noncomputable`, …) or an attribute kind (`local`, `scoped`).
    Prefix,
}

/// The rows of `lean_commands.tsv`, by word.
pub(super) fn command_words() -> &'static HashMap<String, CommandWord> {
    static TABLE: OnceLock<HashMap<String, CommandWord>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = HashMap::new();
        for line in LEAN_COMMANDS.lines() {
            if line.starts_with('#') {
                continue;
            }
            let mut cols = line.split('\t');
            let (Some(word), Some(kind)) = (cols.next(), cols.next()) else {
                continue;
            };
            let kind = match kind {
                "command" => CommandWord::Command,
                "prefix" => CommandWord::Prefix,
                _ => continue,
            };
            table.insert(word.to_string(), kind);
        }
        table
    })
}

/// The command words OxiLean's parser keeps as identifiers outside a declaration position
/// (`f example`, `def c := abbrev`; see `contextual_ident_tests`): its dialect reads them as
/// commands only where a declaration starts.
const IDENTIFIER_WORDS: &[&str] = &["abbrev", "example"];

/// How a command OxiLean's parser does not read ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnreadEnd {
    /// At its matching `end` (`mutual … end`).
    MatchingEnd,
    /// Before the next command.
    NextCommand,
}

/// What the text at the parser's position starts with, read off the tokens without parsing:
/// the frontend asks before a command that then fails to parse (the reading guards of
/// `oxilean_elab::verdict`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandStart {
    /// A command of Lean, by its first word after the doc comment, the attributes and the
    /// modifiers (`theorem`, `def`, `macro_rules`, `variable`; `#` for the `#` commands).
    Command(String),
    /// No command: the first token, as written, and whether it is the first token of its line.
    Other {
        /// The token's text.
        word: String,
        /// Whether no token stands before it on its line.
        line_start: bool,
    },
}

impl Parser {
    /// Whether the current token is a word that starts a command of Lean, or is written before
    /// one (a keyword of Lean: no identifier, no application argument).
    pub(super) fn at_lean_command_keyword(&self) -> bool {
        self.lean_command_word_at(self.pos).is_some()
    }

    /// What the text at the current token starts with (see [`CommandStart`]).
    pub fn peek_command_start(&self) -> CommandStart {
        let mut i = self.pos;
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
                            TokenKind::Eof => break,
                            _ => {}
                        }
                        i += 1;
                    }
                }
                TokenKind::Ident(w)
                    if decl_forms::DECL_MODIFIERS.contains(&w.as_str())
                        || self.lean_command_word_at(i) == Some(CommandWord::Prefix) =>
                {
                    i += 1
                }
                _ => break,
            }
        }
        let token = self.token_at(i);
        let word = match &token.kind {
            TokenKind::Definition => "def".to_string(),
            TokenKind::Hash => "#".to_string(),
            other => other.to_string(),
        };
        if self.is_decl_start_at(i) || self.lean_command_word_at(i) == Some(CommandWord::Command) {
            return CommandStart::Command(word);
        }
        let current = self.current();
        let line_start = match self.pos.checked_sub(1).and_then(|p| self.tokens.get(p)) {
            Some(prev) => prev.span.line < current.span.line,
            None => true,
        };
        CommandStart::Other {
            word: current.kind.to_string(),
            line_start,
        }
    }

    /// The role of the word at token `i` at the start of a command of Lean, if it has one.
    pub(super) fn lean_command_word_at(&self, i: usize) -> Option<CommandWord> {
        match &self.token_at(i).kind {
            TokenKind::Ident(w) if !IDENTIFIER_WORDS.contains(&w.as_str()) => {
                command_words().get(w.as_str()).copied()
            }
            _ => None,
        }
    }

    /// Whether the token at index `i` starts a command of Lean that OxiLean's parser does not
    /// read (`mutual`, `deriving instance`, `macro_rules`, …): a recovery point, as it is for
    /// Lean's parser after an error.
    pub(super) fn unread_command_at(&self, i: usize) -> bool {
        // The modifiers and attribute kinds before a command (`local macro_rules`, `private
        // instance`) belong to it.
        let mut i = i;
        while self.lean_command_word_at(i) == Some(CommandWord::Prefix) {
            i += 1;
        }
        if self.lean_command_word_at(i) != Some(CommandWord::Command) {
            return false;
        }
        // `deriving` after a declaration's body is its `optDeriving` (a part of it); only
        // `deriving instance` / `deriving noncomputable instance` starts a command.
        if matches!(&self.token_at(i).kind, TokenKind::Ident(w) if w == "deriving") {
            return match &self.token_at(i + 1).kind {
                TokenKind::Instance => true,
                TokenKind::Ident(w) if w == "noncomputable" => {
                    self.token_at(i + 2).kind == TokenKind::Instance
                }
                _ => false,
            };
        }
        true
    }

    /// The command at the current token is one OxiLean's parser does not read: the named
    /// outcome at its first word. The parser stands on the last token of the command (its
    /// `end` for `mutual`), as after any command that did not parse.
    pub(super) fn unread_command(&mut self) -> ParseError {
        let start = self.pos;
        let word_tok = self.current().clone();
        let mut words = Vec::new();
        let mut i = start;
        while self.lean_command_word_at(i) == Some(CommandWord::Prefix) {
            words.push(self.token_text(self.token_at(i)));
            i += 1;
        }
        let word = self.token_text(self.token_at(i));
        words.push(if word == "deriving" {
            "deriving instance".to_string()
        } else {
            word.clone()
        });
        let shown = words.join(" ");
        let end = if word == "mutual" {
            UnreadEnd::MatchingEnd
        } else {
            UnreadEnd::NextCommand
        };
        let err = crate::error_impl::other_error(
            format!("OxiLean's parser does not read the command `{shown}` yet"),
            word_tok.span.clone(),
        );
        self.positioned_after_error = true;
        match end {
            UnreadEnd::MatchingEnd => {
                // Lean's `mutual` holds commands up to the `end` that closes it; no command
                // inside it has an `end` of its own.
                let mut i = i + 1;
                loop {
                    match self.token_at(i).kind {
                        TokenKind::End => {
                            self.pos = i;
                            break;
                        }
                        TokenKind::Eof => {
                            self.pos = i.saturating_sub(1).max(start);
                            break;
                        }
                        _ => i += 1,
                    }
                }
                if self.at_unterminated_comment() {
                    self.pos = self.pos.saturating_sub(1).max(start);
                }
            }
            UnreadEnd::NextCommand => {
                // After the command's own words (`deriving instance`), up to the next command
                // outside brackets (a quotation `(theorem …) inside `macro` is no command).
                let mut j = i + 1;
                if word == "deriving" {
                    while !matches!(self.token_at(j).kind, TokenKind::Instance | TokenKind::Eof) {
                        j += 1;
                    }
                    j += 1;
                }
                self.pos = j;
                let mut depth = 0usize;
                while !self.is_eof() {
                    if depth == 0
                        && (self.is_decl_start()
                            || self.unread_command_at(self.pos)
                            || matches!(
                                self.current().kind,
                                TokenKind::End | TokenKind::DocComment(_)
                            ))
                    {
                        break;
                    }
                    match self.current().kind {
                        TokenKind::LParen
                        | TokenKind::LBracket
                        | TokenKind::LBrace
                        | TokenKind::LAngle
                        | TokenKind::LStrictBrace => depth += 1,
                        TokenKind::RParen
                        | TokenKind::RBracket
                        | TokenKind::RBrace
                        | TokenKind::RAngle
                        | TokenKind::RStrictBrace => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    self.pos += 1;
                }
                self.pos = self.pos.saturating_sub(1).max(start);
            }
        }
        err
    }

    /// The names the commands inside the `mutual` block at the current token declare, with
    /// their spans (empty for any other command).
    pub fn peek_mutual_names(&self) -> Vec<(String, crate::tokens::Span)> {
        if !matches!(&self.current().kind, TokenKind::Ident(w) if w == "mutual") {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut i = self.pos + 1;
        loop {
            match self.token_at(i).kind {
                TokenKind::End | TokenKind::Eof => break,
                _ => {}
            }
            if self.is_decl_start_at(i) {
                if let Some(named) = self.declared_name_at(i) {
                    // A modifier and its declaration keyword both start the command.
                    if !out
                        .iter()
                        .any(|(_, s): &(String, crate::tokens::Span)| s.start == named.1.start)
                    {
                        out.push(named);
                    }
                }
            }
            i += 1;
        }
        out
    }
}

impl Parser {
    /// Whether the current token stands in a column past the command's saved position
    /// (Lean's `checkColGt`).
    fn past_command_column(&self) -> bool {
        self.position
            .is_none_or(|col| self.current().span.column > col)
    }

    /// An identifier of a command's list (`universe u v`, `include h`): an identifier past the
    /// command's column that is no keyword of Lean.
    fn at_command_list_ident(&self) -> bool {
        matches!(self.current().kind, TokenKind::Ident(_))
            && self.past_command_column()
            && !self.at_lean_command_keyword()
    }

    /// `universe u v` (`Lean/Parser/Command.lean`: `"universe" >> many1 (ppSpace >> checkColGt
    /// >> ident)`).
    pub(super) fn parse_universe(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        self.advance();
        let mut names = Vec::new();
        while self.at_command_list_ident() {
            names.push(self.parse_ident_token()?);
        }
        if names.is_empty() {
            return Err(self.expected_identifier());
        }
        let end = self.last_span();
        Ok(Located::new(Decl::Universe { names }, start.merge(&end)))
    }

    /// `include h₁ h₂` (`"include" >> many1 (ppSpace >> checkColGt >> ident)`) and `omit h
    /// [inst]` (`"omit" >> many1 (ppSpace >> checkColGt >> (ident <|> Term.instBinder))`).
    pub(super) fn parse_include_omit(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let omit = self.check_ident("omit");
        self.advance();
        let mut targets = Vec::new();
        loop {
            if self.at_command_list_ident() {
                let name = self.parse_ident_token()?;
                targets.push(Binder {
                    name,
                    ty: None,
                    info: BinderKind::Default,
                });
            } else if omit && self.check(&TokenKind::LBracket) && self.past_command_column() {
                self.parse_binder_bracket_group(&mut targets)?;
            } else {
                break;
            }
        }
        if targets.is_empty() {
            return Err(self.expected_identifier());
        }
        let end = self.last_span();
        Ok(Located::new(
            Decl::Include { omit, targets },
            start.merge(&end),
        ))
    }

    /// The identifier at the current token.
    fn parse_ident_token(&mut self) -> Result<String, ParseError> {
        match &self.current().kind {
            TokenKind::Ident(name) => {
                let name = name.clone();
                self.advance();
                Ok(name)
            }
            _ => Err(self.expected_identifier()),
        }
    }

    /// "expected identifier" at the current token.
    fn expected_identifier(&self) -> ParseError {
        ParseError::unexpected(
            vec!["identifier".to_string()],
            self.current().kind.clone(),
            self.current().span.clone(),
        )
    }
}
