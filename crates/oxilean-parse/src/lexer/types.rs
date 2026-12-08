//! Auto-generated module
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use std::collections::VecDeque;

use super::read::{
    is_id_first, is_id_rest, read_field_idx, read_raw_ident, read_token, skip_whitespace, Lexeme,
    LexemeKind,
};
use crate::notation_system::SyntaxEnv;
use crate::tokens::keys::kind_of_lexeme;
use crate::tokens::{Span, StringPart, Token, TokenKind};

/// A lexer mode stack.
#[allow(dead_code)]
#[allow(missing_docs)]
pub struct LexerModeStack {
    /// The stack of modes
    pub stack: Vec<LexerMode>,
}
impl LexerModeStack {
    /// Create a new mode stack starting in Normal mode.
    #[allow(dead_code)]
    pub fn new() -> Self {
        LexerModeStack {
            stack: vec![LexerMode::Normal],
        }
    }
    /// Push a new mode.
    #[allow(dead_code)]
    pub fn push(&mut self, mode: LexerMode) {
        self.stack.push(mode);
    }
    /// Pop the current mode, returning to the previous.
    #[allow(dead_code)]
    pub fn pop(&mut self) -> Option<LexerMode> {
        if self.stack.len() > 1 {
            self.stack.pop()
        } else {
            None
        }
    }
    /// Returns the current mode.
    #[allow(dead_code)]
    pub fn current(&self) -> &LexerMode {
        self.stack.last().unwrap_or(&LexerMode::Normal)
    }
    /// Returns the depth of the stack.
    #[allow(dead_code)]
    pub fn depth(&self) -> usize {
        self.stack.len()
    }
}
/// Lexer for tokenizing OxiLean source code with Lean 4's tokenizer rules
/// (D2): see [`super::read`] for the rules and the functions that read one
/// token at an offset. The lexer is a loop over [`read_token`] plus the one
/// piece of context Lean's parser supplies after a `.` that is a token of its
/// own: a field index (`h.1`) or a raw identifier (`(e).end`, `.inl`).
///
/// A dotted identifier (one identifier for Lean) is emitted as
/// `Ident` `.` `Ident` …, with touching spans; the parts after the first
/// are never keywords. On top of Lean's tokens the lexer reads OxiLean's doc
/// comments (`/-- … -/`, `--- …`) and interpolated strings (`s!"…{e}…"`).
/// Spans are character offsets.
pub struct Lexer {
    /// Input source code
    input: Vec<char>,
    /// Current position
    pos: usize,
    /// Current line (1-indexed)
    line: usize,
    /// Current column (1-indexed)
    column: usize,
    /// The syntax environment whose token table decides the symbolic tokens
    env: SyntaxEnv,
    /// Tokens already read but not yet returned (the rest of a dotted
    /// identifier).
    pending: VecDeque<Token>,
    /// After a `.` token: whether whitespace came before that dot (rule 9).
    after_dot: Option<bool>,
}
impl Lexer {
    /// Create a new lexer from source code, with the core syntax environment.
    pub fn new(input: &str) -> Self {
        Self::with_env(input, &SyntaxEnv::core())
    }
    /// Create a lexer whose symbolic tokens come from `env`'s token table.
    pub fn with_env(input: &str, env: &SyntaxEnv) -> Self {
        Self {
            input: input.chars().collect(),
            pos: 0,
            line: 1,
            column: 1,
            env: env.clone(),
            pending: VecDeque::new(),
            after_dot: None,
        }
    }
    /// Create a lexer that starts at character offset `offset` of `input`,
    /// at the given line and column (to re-lex the rest of a file after its
    /// token table changed).
    pub fn with_env_at(
        input: &str,
        env: &SyntaxEnv,
        offset: usize,
        line: usize,
        column: usize,
    ) -> Self {
        let mut lexer = Self::with_env(input, env);
        lexer.pos = offset.min(lexer.input.len());
        lexer.line = line;
        lexer.column = column;
        lexer
    }
    /// The current character offset.
    pub fn offset(&self) -> usize {
        self.pos
    }
    /// The environment whose token table the lexer uses.
    pub fn env(&self) -> &SyntaxEnv {
        &self.env
    }
    /// Get the current character without consuming it.
    fn peek(&self) -> Option<char> {
        self.input.get(self.pos).copied()
    }
    /// Get the character at offset from current position.
    fn peek_ahead(&self, offset: usize) -> Option<char> {
        self.input.get(self.pos + offset).copied()
    }
    /// Consume and return the current character.
    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(ch)
    }
    /// Advance to the character offset `end`.
    fn advance_to(&mut self, end: usize) {
        while self.pos < end && self.advance().is_some() {}
    }
    /// The line and column of the character offset `at` (not before the
    /// current position).
    fn line_col_at(&self, at: usize) -> (usize, usize) {
        let (mut line, mut col) = (self.line, self.column);
        for c in &self.input[self.pos..at.min(self.input.len())] {
            if *c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }
    /// A token for the characters `start..end`, at the current position
    /// (which must be `start`); the lexer moves past it.
    fn emit(&mut self, kind: TokenKind, end: usize) -> Token {
        let (start, line, col) = (self.pos, self.line, self.column);
        self.advance_to(end);
        Token::new(kind, Span::new(start, self.pos, line, col))
    }
    /// A token for `start..end` further ahead (a later part of a dotted
    /// identifier), without moving.
    fn token_at(&self, kind: TokenKind, start: usize, end: usize) -> Token {
        let (line, col) = self.line_col_at(start);
        Token::new(kind, Span::new(start, end, line, col))
    }
    /// Lex a block doc comment: `/-- ... -/`.
    fn lex_block_doc_comment(
        &mut self,
        start: usize,
        start_line: usize,
        start_col: usize,
    ) -> Token {
        self.advance();
        self.advance();
        self.advance();
        if self.peek() == Some(' ') {
            self.advance();
        }
        let mut s = String::new();
        let mut depth = 1;
        while depth > 0 {
            match self.peek() {
                Some('/') if self.peek_ahead(1) == Some('-') => {
                    self.advance();
                    self.advance();
                    depth += 1;
                    if depth > 1 {
                        s.push_str("/-");
                    }
                }
                Some('-') if self.peek_ahead(1) == Some('/') => {
                    depth -= 1;
                    if depth > 0 {
                        s.push_str("-/");
                    }
                    self.advance();
                    self.advance();
                }
                Some(ch) => {
                    s.push(ch);
                    self.advance();
                }
                None => break,
            }
        }
        let s = s.trim_end().to_string();
        Token::new(
            TokenKind::DocComment(s),
            Span::new(start, self.pos, start_line, start_col),
        )
    }
    /// Parse an escape sequence inside a string or char literal.
    /// Returns the resolved character or None on error.
    fn parse_escape_char(&mut self) -> Option<char> {
        let mut chars = self.input[self.pos..].iter().copied().peekable();
        let before = self.input.len() - self.pos;
        let c = decode_escape(&mut chars);
        let consumed = before - chars.count();
        for _ in 0..consumed {
            self.advance();
        }
        c
    }
    /// Lex an interpolated string: `s!"hello {name}"`.
    /// Assumes `s` and `!` have NOT been consumed yet; we are at 's'.
    fn lex_interpolated_string(
        &mut self,
        start: usize,
        start_line: usize,
        start_col: usize,
    ) -> Token {
        self.advance();
        self.advance();
        self.advance();
        let mut parts: Vec<StringPart> = Vec::new();
        let mut current_lit = String::new();
        while let Some(ch) = self.peek() {
            if ch == '"' {
                self.advance();
                if !current_lit.is_empty() {
                    parts.push(StringPart::Literal(current_lit));
                }
                return Token::new(
                    TokenKind::InterpolatedString(parts),
                    Span::new(start, self.pos, start_line, start_col),
                );
            } else if ch == '{' {
                self.advance();
                if !current_lit.is_empty() {
                    parts.push(StringPart::Literal(current_lit.clone()));
                    current_lit.clear();
                }
                let mut interp_tokens = Vec::new();
                let mut depth = 1;
                loop {
                    let tok = self.next_token();
                    match &tok.kind {
                        TokenKind::LBrace => depth += 1,
                        TokenKind::RBrace => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        TokenKind::Eof => break,
                        _ => {}
                    }
                    interp_tokens.push(tok);
                }
                parts.push(StringPart::Interpolation(interp_tokens));
            } else if ch == '\\' {
                self.advance();
                if let Some(escaped) = self.parse_escape_char() {
                    current_lit.push(escaped);
                } else {
                    current_lit.push('?');
                }
            } else {
                current_lit.push(ch);
                self.advance();
            }
        }
        // `interpolatedStrFn`: the string runs to the end of the input, where Lean reports
        // "expected unterminated string literal" (`mkError`).
        Token::new(
            TokenKind::Error("expected unterminated string literal".to_string()),
            Span::new(self.pos, self.pos, self.line, self.column),
        )
    }
    /// The token kind of an identifier-shaped text: a keyword of OxiLean's
    /// grammar, `_`, or an identifier.
    fn word_kind(text: &str) -> TokenKind {
        keyword_kind(text).unwrap_or_else(|| TokenKind::Ident(text.to_string()))
    }
    /// Turn a lexeme into tokens: the first is returned, the rest (the later
    /// parts of a dotted identifier) are queued. `raw`: the identifier was
    /// read after a `.` and its parts are never keywords.
    fn emit_lexeme(&mut self, lexeme: Lexeme, raw: bool) -> Token {
        let text = lexeme.text(&self.input);
        let kind = match &lexeme.kind {
            LexemeKind::Ident => return self.emit_ident(&lexeme, raw),
            LexemeKind::Token => {
                let ident_shaped = text.chars().next().is_some_and(is_id_first)
                    && text.chars().skip(1).all(is_id_rest);
                if ident_shaped {
                    Self::word_kind(&text)
                } else {
                    kind_of_lexeme(&text)
                }
            }
            LexemeKind::Nat | LexemeKind::FieldIdx => match nat_value(&text) {
                Some(n) => TokenKind::Nat(n),
                // Lean's literals are unbounded; OxiLean's are 64-bit. A
                // larger one is an error rather than a wrong value.
                None => TokenKind::Error(format!(
                    "natural number literal `{text}` is beyond the 64-bit range OxiLean supports"
                )),
            },
            LexemeKind::Scientific => {
                let digits: String = text.chars().filter(|c| *c != '_').collect();
                TokenKind::Float(digits.parse().unwrap_or(0.0))
            }
            LexemeKind::Str => TokenKind::String(string_value(&text)),
            LexemeKind::Char => {
                let inner: Vec<char> = text.chars().collect();
                let body = &inner[1..inner.len().saturating_sub(1)];
                let mut chars = body.iter().copied().peekable();
                match chars.next() {
                    Some('\\') => match decode_escape(&mut chars) {
                        Some(c) => TokenKind::Char(c),
                        None => TokenKind::Error("invalid escape in char literal".to_string()),
                    },
                    Some(c) => TokenKind::Char(c),
                    None => TokenKind::Error("empty char literal".to_string()),
                }
            }
            LexemeKind::NameLit => {
                let names: Vec<String> = lexeme.parts.iter().map(|p| p.name(&self.input)).collect();
                TokenKind::NameLit(names.join("."))
            }
            LexemeKind::Error(msg) if super::read::is_literal_error_message(msg) => {
                // Lean's error of a literal: an empty token where Lean puts the message; the
                // lexer reads on where Lean's command loop does (`read::LITERAL_ERRORS`).
                let token =
                    self.token_at(TokenKind::Error(msg.clone()), lexeme.start, lexeme.start);
                self.advance_to(lexeme.end);
                return token;
            }
            LexemeKind::Error(msg) => {
                // A token of Lean's table that OxiLean's lexer has no token for (`▸` before it
                // was read, `$`, `‹`, `⋯`, …): the error names Lean's token and covers it.
                if msg == "token expected" {
                    let ahead: String = self.input[lexeme.start..].iter().take(48).collect();
                    if let Some(row) = crate::tokens::lean_table::longest_lean_token(&ahead)
                        .filter(|row| !row.is_read())
                    {
                        let end = lexeme.start + row.text.chars().count();
                        return self.emit(
                            TokenKind::Error(crate::tokens::lean_table::unread_token_message(
                                &row.text,
                            )),
                            end,
                        );
                    }
                }
                let msg = if msg == "token expected" {
                    match self.peek() {
                        Some(ch) => format!("unexpected character: {ch}"),
                        None => msg.clone(),
                    }
                } else {
                    msg.clone()
                };
                TokenKind::Error(msg)
            }
        };
        self.emit(kind, lexeme.end)
    }
    /// The tokens of a (dotted) identifier: the first part, then `.` and
    /// each later part, with touching spans.
    fn emit_ident(&mut self, lexeme: &Lexeme, raw: bool) -> Token {
        let single = lexeme.parts.len() == 1;
        let mut queued = Vec::new();
        for (i, part) in lexeme.parts.iter().enumerate().skip(1) {
            let dot_start = lexeme.parts[i - 1].end;
            queued.push(self.token_at(TokenKind::Dot, dot_start, dot_start + 1));
            queued.push(self.token_at(
                TokenKind::Ident(part.name(&self.input)),
                part.start,
                part.end,
            ));
        }
        let first = lexeme.parts.first().copied();
        let kind = match first {
            Some(part) if part.escaped => TokenKind::Ident(part.name(&self.input)),
            Some(part) if single && !raw => Self::word_kind(&part.name(&self.input)),
            Some(part) => TokenKind::Ident(part.name(&self.input)),
            None => TokenKind::Error("identifier expected".to_string()),
        };
        let end = first.map_or(lexeme.end, |p| p.end);
        let token = self.emit(kind, end);
        self.advance_to(lexeme.end);
        self.pending.extend(queued);
        token
    }
    /// Get the next token.
    pub fn next_token(&mut self) -> Token {
        if let Some(tok) = self.pending.pop_front() {
            return tok;
        }
        let ws_start = self.pos;
        match skip_whitespace(&self.input, self.pos) {
            Ok(p) => self.advance_to(p),
            Err(e) => {
                self.after_dot = None;
                let kind = match e.kind {
                    LexemeKind::Error(msg) => TokenKind::Error(msg),
                    _ => TokenKind::Error("unterminated comment".to_string()),
                };
                return self.emit(kind, e.end);
            }
        }
        let had_ws = self.pos > ws_start || self.pos == 0;
        let dot = self.after_dot.take();
        let start = self.pos;
        let start_line = self.line;
        let start_col = self.column;
        let Some(ch) = self.peek() else {
            return Token::new(
                TokenKind::Eof,
                Span::new(start, start, start_line, start_col),
            );
        };
        if ch == '/' && self.peek_ahead(1) == Some('-') && self.peek_ahead(2) == Some('-') {
            return self.lex_block_doc_comment(start, start_line, start_col);
        }
        if ch == 's' && self.peek_ahead(1) == Some('!') && self.peek_ahead(2) == Some('"') {
            return self.lex_interpolated_string(start, start_line, start_col);
        }
        // Rule 9: right after a `.` token, a field index (only when the dot
        // touches the term before it) or a raw identifier.
        if let (Some(dot_ws_before), false) = (dot, had_ws) {
            if !dot_ws_before {
                if let Some(l) = read_field_idx(&self.input, self.pos) {
                    return self.emit_lexeme(l, true);
                }
            }
            if let Some(l) = read_raw_ident(&self.input, self.pos) {
                return self.emit_lexeme(l, true);
            }
        }
        match read_token(&self.input, self.pos, &self.env) {
            Some(l) => {
                let is_dot =
                    matches!(l.kind, LexemeKind::Token) && l.end == l.start + 1 && ch == '.';
                let tok = self.emit_lexeme(l, false);
                if is_dot {
                    self.after_dot = Some(had_ws);
                }
                tok
            }
            None => Token::new(
                TokenKind::Eof,
                Span::new(start, start, start_line, start_col),
            ),
        }
    }
    /// Tokenize the entire input.
    pub fn tokenize(&mut self) -> Vec<Token> {
        let mut tokens = Vec::new();
        loop {
            let tok = self.next_token();
            let is_eof = matches!(tok.kind, TokenKind::Eof);
            tokens.push(tok);
            if is_eof {
                break;
            }
        }
        tokens
    }
}
/// The keyword kinds of OxiLean's grammar (and `_`), by text.
pub fn keyword_kind(text: &str) -> Option<TokenKind> {
    Some(match text {
        "axiom" => TokenKind::Axiom,
        "definition" | "def" => TokenKind::Definition,
        "theorem" => TokenKind::Theorem,
        "lemma" => TokenKind::Lemma,
        "opaque" => TokenKind::Opaque,
        "inductive" => TokenKind::Inductive,
        "structure" => TokenKind::Structure,
        "class" => TokenKind::Class,
        "instance" => TokenKind::Instance,
        "namespace" => TokenKind::Namespace,
        "section" => TokenKind::Section,
        "variable" => TokenKind::Variable,
        "variables" => TokenKind::Variables,
        "parameter" => TokenKind::Parameter,
        "parameters" => TokenKind::Parameters,
        "constant" => TokenKind::Constant,
        "constants" => TokenKind::Constants,
        "end" => TokenKind::End,
        "import" => TokenKind::Import,
        "export" => TokenKind::Export,
        "open" => TokenKind::Open,
        "attribute" => TokenKind::Attribute,
        "return" => TokenKind::Return,
        "Type" => TokenKind::Type,
        "Prop" => TokenKind::Prop,
        "Sort" => TokenKind::Sort,
        "fun" => TokenKind::Fun,
        "forall" => TokenKind::Forall,
        "let" => TokenKind::Let,
        "in" => TokenKind::In,
        "if" => TokenKind::If,
        "then" => TokenKind::Then,
        "else" => TokenKind::Else,
        "match" => TokenKind::Match,
        "with" => TokenKind::With,
        "do" => TokenKind::Do,
        "have" => TokenKind::Have,
        "suffices" => TokenKind::Suffices,
        "show" => TokenKind::Show,
        "where" => TokenKind::Where,
        "from" => TokenKind::From,
        "by" => TokenKind::By,
        "exists" => TokenKind::Exists,
        "_" => TokenKind::Underscore,
        _ => return None,
    })
}
/// Decode one escape after a backslash (the backslash already consumed):
/// `\n \t \r \\ \" \' \0`, `\xHH`, `\uHHHH`, `\u{H…}`. `None` for an
/// invalid escape.
fn decode_escape(chars: &mut std::iter::Peekable<impl Iterator<Item = char>>) -> Option<char> {
    match chars.next()? {
        'n' => Some('\n'),
        't' => Some('\t'),
        'r' => Some('\r'),
        '0' => Some('\0'),
        'x' => {
            let hi = chars.next()?.to_digit(16)?;
            let lo = chars.next()?.to_digit(16)?;
            char::from_u32(hi * 16 + lo)
        }
        'u' => {
            let mut code = 0u32;
            if chars.peek() == Some(&'{') {
                chars.next();
                let mut digits = 0;
                loop {
                    let c = chars.next()?;
                    if c == '}' {
                        break;
                    }
                    code = code.checked_mul(16)?.checked_add(c.to_digit(16)?)?;
                    digits += 1;
                }
                if digits == 0 {
                    return None;
                }
            } else {
                for _ in 0..4 {
                    code = code * 16 + chars.next()?.to_digit(16)?;
                }
            }
            char::from_u32(code)
        }
        other => Some(other),
    }
}
/// The value of a natural number literal's text (`_` separators, `0b` /
/// `0o` / `0x` prefixes); `None` beyond `u64`.
fn nat_value(text: &str) -> Option<u64> {
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    let lower = digits.to_ascii_lowercase();
    let (radix, body) = if let Some(rest) = lower.strip_prefix("0x") {
        (16, rest)
    } else if let Some(rest) = lower.strip_prefix("0b") {
        (2, rest)
    } else if let Some(rest) = lower.strip_prefix("0o") {
        (8, rest)
    } else {
        (10, lower.as_str())
    };
    u64::from_str_radix(body, radix).ok()
}
/// The value of a string literal's text (plain with escapes and gaps, or
/// raw).
fn string_value(text: &str) -> String {
    if let Some(rest) = text.strip_prefix('r') {
        let hashes = rest.chars().take_while(|c| *c == '#').count();
        let inner = &rest[hashes..];
        let inner = inner.strip_prefix('"').unwrap_or(inner);
        let inner = &inner[..inner.len().saturating_sub(1 + hashes)];
        return inner.to_string();
    }
    let body = text.strip_prefix('"').unwrap_or(text);
    let body = body.strip_suffix('"').unwrap_or(body);
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'\n') {
            // A string gap: the newline and the indentation after it.
            chars.next();
            while chars
                .peek()
                .is_some_and(|c| *c == ' ' || *c == '\t' || *c == '\r')
            {
                chars.next();
            }
            continue;
        }
        out.push(decode_escape(&mut chars).unwrap_or('?'));
    }
    out
}
/// A simple string scanner with position tracking.
#[allow(dead_code)]
#[allow(missing_docs)]
pub struct Scanner<'a> {
    /// The source text
    src: &'a str,
    /// Current byte position
    pos: usize,
    /// Current line number (1-based)
    line: usize,
    /// Current column number (1-based)
    col: usize,
}
impl<'a> Scanner<'a> {
    /// Create a new scanner at the start of the source.
    #[allow(dead_code)]
    pub fn new(src: &'a str) -> Self {
        Scanner {
            src,
            pos: 0,
            line: 1,
            col: 1,
        }
    }
    /// Peek at the current character without consuming it.
    #[allow(dead_code)]
    pub fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }
    /// Consume the next character.
    #[allow(dead_code)]
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<char> {
        let c = self.src[self.pos..].chars().next()?;
        self.pos += c.len_utf8();
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }
    /// Returns true if the scanner is at the end.
    #[allow(dead_code)]
    pub fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }
    /// Returns the current position.
    #[allow(dead_code)]
    pub fn position(&self) -> usize {
        self.pos
    }
    /// Returns the current line.
    #[allow(dead_code)]
    pub fn line(&self) -> usize {
        self.line
    }
    /// Returns the current column.
    #[allow(dead_code)]
    pub fn col(&self) -> usize {
        self.col
    }
    /// Skip whitespace.
    #[allow(dead_code)]
    pub fn skip_whitespace(&mut self) {
        while self.peek().map(|c| c.is_whitespace()).unwrap_or(false) {
            self.next();
        }
    }
    /// Consume characters while the predicate holds, returning the matched slice.
    #[allow(dead_code)]
    pub fn consume_while<F: Fn(char) -> bool>(&mut self, pred: F) -> &'a str {
        let start = self.pos;
        while self.peek().is_some_and(&pred) {
            self.next();
        }
        &self.src[start..self.pos]
    }
    /// Returns the remaining source.
    #[allow(dead_code)]
    pub fn remaining(&self) -> &'a str {
        &self.src[self.pos..]
    }
}
/// A lexer position record for backtracking.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Clone, Copy)]
pub struct LexerPos {
    /// Byte offset
    pub offset: usize,
    /// Line number
    pub line: usize,
    /// Column number
    pub col: usize,
}
/// A lexer rule table.
#[allow(dead_code)]
#[allow(missing_docs)]
pub struct LexerRuleTable {
    /// All rules in this table
    pub rules: Vec<LexerRule>,
}
impl LexerRuleTable {
    /// Create a new empty table.
    #[allow(dead_code)]
    pub fn new() -> Self {
        LexerRuleTable { rules: Vec::new() }
    }
    /// Add a rule.
    #[allow(dead_code)]
    pub fn add(&mut self, rule: LexerRule) {
        self.rules.push(rule);
    }
    /// Find the first rule whose start class matches a character.
    #[allow(dead_code)]
    pub fn find_rule(&self, c: char) -> Option<&LexerRule> {
        self.rules.iter().find(|r| r.start.matches(c))
    }
    /// Returns the number of rules.
    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.rules.len()
    }
    /// Returns true if the table is empty.
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}
/// A token category for grouping.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenCategory {
    /// Identifier tokens
    Ident,
    /// Keyword tokens
    Keyword,
    /// Literal tokens
    Literal,
    /// Operator tokens
    Operator,
    /// Delimiter tokens (parens, brackets, etc.)
    Delimiter,
    /// Whitespace/trivia tokens
    Trivia,
    /// EOF token
    Eof,
}
/// A token diff record showing insertions/deletions between two token sequences.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Clone)]
pub struct TokenDiff {
    /// Number of tokens only in left
    pub only_left: usize,
    /// Number of tokens only in right
    pub only_right: usize,
    /// Number of matching tokens
    pub matching: usize,
}
/// A summary of a lexed file.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Default)]
pub struct LexSummary {
    /// Total token count
    pub token_count: usize,
    /// Number of identifier tokens
    pub ident_count: usize,
    /// Number of keyword tokens
    pub keyword_count: usize,
    /// Number of operator tokens
    pub operator_count: usize,
    /// Number of literal tokens
    pub literal_count: usize,
    /// Number of comment tokens
    pub comment_count: usize,
    /// Number of whitespace tokens
    pub whitespace_count: usize,
}
impl LexSummary {
    /// Create a new empty summary.
    #[allow(dead_code)]
    pub fn new() -> Self {
        LexSummary::default()
    }
    /// Format the summary as a string.
    #[allow(dead_code)]
    pub fn format(&self) -> String {
        format!(
            "tokens={} idents={} keywords={} ops={} literals={} comments={} ws={}",
            self.token_count,
            self.ident_count,
            self.keyword_count,
            self.operator_count,
            self.literal_count,
            self.comment_count,
            self.whitespace_count
        )
    }
}
/// A keyword trie node for fast keyword detection.
#[allow(dead_code)]
#[allow(missing_docs)]
pub struct KeywordTrie {
    /// Children by character
    children: std::collections::HashMap<char, KeywordTrie>,
    /// Whether this node is a terminal keyword
    pub is_keyword: bool,
}
impl KeywordTrie {
    /// Create an empty trie.
    #[allow(dead_code)]
    pub fn new() -> Self {
        KeywordTrie {
            children: std::collections::HashMap::new(),
            is_keyword: false,
        }
    }
    /// Insert a keyword into the trie.
    #[allow(dead_code)]
    pub fn insert(&mut self, keyword: &str) {
        let mut node = self;
        for c in keyword.chars() {
            node = node.children.entry(c).or_default();
        }
        node.is_keyword = true;
    }
    /// Check if a string is in the trie.
    #[allow(dead_code)]
    pub fn contains(&self, s: &str) -> bool {
        let mut node = self;
        for c in s.chars() {
            match node.children.get(&c) {
                Some(child) => node = child,
                None => return false,
            }
        }
        node.is_keyword
    }
}
/// A lexer rule: a name, a start class, and a continuation class.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Clone)]
pub struct LexerRule {
    /// Name of the token kind produced
    pub kind: String,
    /// Character class for the first character
    pub start: CharClass,
    /// Character class for continuation characters
    pub cont: CharClass,
}
impl LexerRule {
    /// Create a new lexer rule.
    #[allow(dead_code)]
    pub fn new(kind: &str, start: CharClass, cont: CharClass) -> Self {
        LexerRule {
            kind: kind.to_string(),
            start,
            cont,
        }
    }
}
/// A trivia (whitespace/comment) accumulator.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Default)]
pub struct TriviaAccumulator {
    /// Accumulated trivia text
    pub text: String,
    /// Whether any newlines were found
    pub has_newlines: bool,
}
impl TriviaAccumulator {
    /// Create a new accumulator.
    #[allow(dead_code)]
    pub fn new() -> Self {
        TriviaAccumulator {
            text: String::new(),
            has_newlines: false,
        }
    }
    /// Add trivia text.
    #[allow(dead_code)]
    pub fn push(&mut self, s: &str) {
        if s.contains('\n') {
            self.has_newlines = true;
        }
        self.text.push_str(s);
    }
    /// Clear the accumulator.
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.text.clear();
        self.has_newlines = false;
    }
}
/// A simple character frequency table over a source string.
#[allow(dead_code)]
#[allow(missing_docs)]
pub struct CharFreqTable {
    /// Frequency counts indexed by char code (0..128)
    pub counts: [u32; 128],
}
impl CharFreqTable {
    /// Build a frequency table from source.
    #[allow(dead_code)]
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(src: &str) -> Self {
        let mut counts = [0u32; 128];
        for c in src.chars() {
            if (c as usize) < 128 {
                counts[c as usize] += 1;
            }
        }
        CharFreqTable { counts }
    }
    /// Get the count for a character.
    #[allow(dead_code)]
    pub fn count(&self, c: char) -> u32 {
        if (c as usize) < 128 {
            self.counts[c as usize]
        } else {
            0
        }
    }
}
/// A simple tokenisation result with raw text.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Clone)]
pub struct RawToken {
    /// Kind string
    pub kind: String,
    /// Raw text of the token
    pub text: String,
    /// Start byte offset
    pub start: usize,
    /// End byte offset
    pub end: usize,
    /// Line number
    pub line: usize,
    /// Column number
    pub col: usize,
}
/// A filtered view of a token sequence.
#[allow(dead_code)]
#[allow(missing_docs)]
pub struct FilteredTokenStream {
    /// The underlying tokens
    pub tokens: Vec<RawToken>,
    /// Current index
    pos: usize,
}
impl FilteredTokenStream {
    /// Create from a token list, filtering out whitespace.
    #[allow(dead_code)]
    pub fn new(tokens: Vec<RawToken>) -> Self {
        let tokens = tokens.into_iter().filter(|t| t.kind != "WS").collect();
        FilteredTokenStream { tokens, pos: 0 }
    }
    /// Peek at the current token.
    #[allow(dead_code)]
    pub fn peek(&self) -> Option<&RawToken> {
        self.tokens.get(self.pos)
    }
    /// Consume the current token.
    #[allow(dead_code)]
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&RawToken> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }
    /// Returns true if at end.
    #[allow(dead_code)]
    pub fn is_eof(&self) -> bool {
        self.pos >= self.tokens.len()
    }
    /// Returns remaining token count.
    #[allow(dead_code)]
    pub fn remaining(&self) -> usize {
        self.tokens.len().saturating_sub(self.pos)
    }
    /// Returns position.
    #[allow(dead_code)]
    pub fn position(&self) -> usize {
        self.pos
    }
}
/// A simple character class for lexer rules.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Clone)]
pub enum CharClass {
    /// Matches any ASCII letter
    Alpha,
    /// Matches any ASCII digit
    Digit,
    /// Matches any ASCII alphanumeric
    AlphaNum,
    /// Matches whitespace
    Whitespace,
    /// Matches a specific character
    Exact(char),
    /// Matches any character in a set
    OneOf(Vec<char>),
    /// Matches any character not in a set
    NoneOf(Vec<char>),
}
impl CharClass {
    /// Returns true if the character matches this class.
    #[allow(dead_code)]
    pub fn matches(&self, c: char) -> bool {
        match self {
            CharClass::Alpha => c.is_ascii_alphabetic(),
            CharClass::Digit => c.is_ascii_digit(),
            CharClass::AlphaNum => c.is_ascii_alphanumeric(),
            CharClass::Whitespace => c.is_whitespace(),
            CharClass::Exact(x) => c == *x,
            CharClass::OneOf(set) => set.contains(&c),
            CharClass::NoneOf(set) => !set.contains(&c),
        }
    }
}
/// A lexer mode for context-sensitive lexing.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LexerMode {
    /// Normal mode
    Normal,
    /// Inside a string literal
    StringLit,
    /// Inside a comment
    Comment,
    /// Inside a tactic block
    Tactic,
}
/// A lexer state machine with explicit transitions.
#[allow(dead_code)]
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LexerState {
    /// Initial state
    Start,
    /// Scanning identifier
    Ident,
    /// Scanning number
    Number,
    /// Scanning operator
    Operator,
    /// Scanning string
    StringStart,
    /// Scanning line comment
    LineComment,
    /// Done
    Done,
}
/// A utility to find the line boundaries in a source string.
#[allow(dead_code)]
#[allow(missing_docs)]
pub struct LineMap {
    /// Byte offsets of each line start
    pub line_starts: Vec<usize>,
}
impl LineMap {
    /// Build a LineMap from source text.
    #[allow(dead_code)]
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(src: &str) -> Self {
        let mut line_starts = vec![0];
        for (i, c) in src.char_indices() {
            if c == '\n' {
                line_starts.push(i + 1);
            }
        }
        LineMap { line_starts }
    }
    /// Returns the line number (1-based) for a byte offset.
    #[allow(dead_code)]
    pub fn line_for_offset(&self, offset: usize) -> usize {
        match self.line_starts.binary_search(&offset) {
            Ok(idx) => idx + 1,
            Err(idx) => idx,
        }
    }
    /// Returns the column (1-based) for a byte offset.
    #[allow(dead_code)]
    pub fn col_for_offset(&self, offset: usize) -> usize {
        let line = self.line_for_offset(offset);
        let line_start = self.line_starts.get(line - 1).copied().unwrap_or(0);
        offset - line_start + 1
    }
    /// Returns the total number of lines.
    #[allow(dead_code)]
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }
}

#[cfg(test)]
mod exponent_tests;
