//! Ordinary tactics inside a tactic block: a name and its arguments.
//!
//! The present parser has no grammar of individual tactics, so the arguments of a tactic are
//! read as tokens up to the end of the tactic, which is where Lean's grammar of the tactic would
//! stop as well, in the cases the lists of `tactic_parser/names.rs` cover:
//!
//! * at the top level of the tactic (outside brackets): `;`, `<;>`, a closing bracket that was not
//!   opened inside the tactic, `then` / `else`, `where`, the end of the input, a declaration
//!   keyword at the start of a line;
//! * a line break before a token in a column before the tactic sequence, or in its column when
//!   the token can start a tactic (Lean's `checkColGe` / `checkColEq` of `sepByIndent` and the
//!   `checkColGt` of application arguments);
//! * `,` unless the tactic takes comma lists (`use a, b`, `cases a, b`) or a binder notation of a
//!   term is open (`∀ x, p x`, `∑ i in s, f i`): `⟨by simp, by ring⟩`;
//! * `:` unless the tactic takes one (`have h : p`, `cases h : e`, `ext x : 2`) or a binder is
//!   open (`fun x : T => …`): `(by simp : a = b)`;
//! * `|` inside an alternative of `first` or of a `with` alternative, or when it starts an
//!   alternative `| … => …` (a `by` block in a term `match`), unless the tactic takes patterns
//!   with `|` (`rcases h with a | b`).
//!
//! Structure inside the arguments:
//!
//! * a `by` among them is a nested [`TacticBlock`] ([`TacticArg::By`]);
//! * `cases` / `induction` / `match` / `fun_induction` / `fun_cases` `… with | lhs => rhs`, and
//!   `intro | lhs => rhs`, have alternatives ([`TacticArg::Alt`]);
//! * `conv … => tacs`, `on_goal n => tacs`, `set_option … in tacs`, `open … in tacs`,
//!   `classical tacs`, `focus tacs`, `iterate n tacs` … have a tactic sequence
//!   ([`TacticArg::Seq`]);
//! * the first argument of `exact`, `apply`, `refine`, `show`, `change`, … is read by the term
//!   parser when it can read all of it ([`TacticArg::Term`]); otherwise it is kept as tokens.
//!
//! [`TacticBlock`]: crate::tactic_parser::TacticBlock

use super::Parser;
use crate::ast_impl::Located;
use crate::error_impl::ParseError;
use crate::tactic_parser::block::{
    AltRhs, TacticAlt, TacticArg, TacticCall, TacticKind, TacticNode,
};
use crate::tactic_parser::names::{
    listed, ALT_TACTICS, ARROW_SEQ_TACTICS, COLON_TACTICS, COMMA_TACTICS, IN_SEQ_TACTICS,
    PATTERN_BAR_TACTICS, PREFIX_SEQ_TACTICS, RESERVED_WORDS, TERM_LIST_TACTICS, TERM_TACTICS,
};
use crate::tokens::TokenKind;

/// What the argument scan of one tactic has seen so far.
struct Scan {
    /// The tactic's name.
    name: String,
    /// Bracket depth inside the tactic.
    depth: usize,
    /// The binder notations of a term that are open at the top level (`fun`, `∀`, `∃`, `∑` …),
    /// innermost last, each with the token that ends its binders: until then a `,` belongs to
    /// the term. After the separator (`=>` of `fun`, `,` of `∀`) the binders are closed and a
    /// `,` ends the term again (Lean: `fun x => a, b` ends the term at `,`).
    binders: Vec<BinderEnd>,
    /// A binder notation was opened at the top level: its `:` and `|` belong to the term, also
    /// in the body (the present parser reads the body as tokens; `|` there is also the first
    /// token of `<|`, `|>.` and Mathlib's `|x|`, which its lexer splits).
    binder_seen: bool,
    /// Depth inside notation brackets that are no bracket tokens of the term grammar (`⁅a, b⁆`,
    /// `⟪x, y⟫`, `K⟮x, y⟯`, …): a `,` inside them belongs to the notation.
    notation_depth: usize,
    /// `with` was seen at the top level.
    seen_with: bool,
    /// The closing tokens of the brackets open inside the tactic, innermost last.
    closers: Vec<TokenKind>,
}

/// The token that closes the binders of a binder notation inside a tactic's arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BinderEnd {
    /// `fun x => e`, `λ x ↦ e`.
    FatArrow,
    /// `∀ x, p`, `∃ x, p`, `∑ x ∈ s, f x`, …
    Comma,
    /// `match … with | …` and `fun | … => …`: the alternatives' `|` belong to the term until the
    /// tactic ends.
    Never,
}

impl Scan {
    /// Whether the binders of a binder notation are open at the top level.
    fn binder_open(&self) -> bool {
        !self.binders.is_empty()
    }
}

/// Whether the argument `arg` can be the last token of a complete term (an identifier, a literal
/// or a closing bracket), after which `by` cannot continue an application.
fn ends_a_term(arg: &TacticArg) -> bool {
    match arg {
        TacticArg::Token(t) => {
            let v = t.value.as_str();
            matches!(v, ")" | "]" | "}" | "⟩" | "⦄")
                || v.chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '"' || c == '\'')
                    && !is_term_keyword(v)
        }
        _ => false,
    }
}

/// Keywords after which a term (possibly `by`) follows.
fn is_term_keyword(v: &str) -> bool {
    matches!(
        v,
        "fun" | "from" | "then" | "else" | "do" | "at" | "with" | "using" | "in"
    )
}

/// Characters that start a binder notation (`∑ i in s, f i`, `⋃ i, s i`, `∀ x, p x`).
const BINDER_HEADS: &[char] = &[
    '∑', '∏', '⋃', '⋂', '⨆', '⨅', '∫', '∮', '⨁', '⨂', '∐', '∀', '∃', 'λ',
];

/// Opening brackets of notations (Lean and Mathlib tokens) that the term grammar of the present
/// parser has no bracket token for.
const NOTATION_OPENERS: &[&str] = &["⁅", "⟪", "⟮", "⟦", "⌊", "⌈", "⦋", "⟬", "⦇"];

/// The closing brackets of [`NOTATION_OPENERS`], in the same order.
const NOTATION_CLOSERS: &[&str] = &["⁆", "⟫", "⟯", "⟧", "⌋", "⌉", "⦌", "⟭", "⦈"];

impl Parser {
    /// An ordinary tactic: its name and its arguments.
    pub(super) fn parse_tactic_call(&mut self) -> Result<TacticNode, ParseError> {
        let first = self.pos;
        let name_token = self.current().clone();
        let name = self.token_text(&name_token);
        self.advance();
        let mut args = Vec::new();
        if listed(PREFIX_SEQ_TACTICS, &name) {
            if name == "iterate" && matches!(self.current().kind, TokenKind::Nat(_)) {
                args.push(TacticArg::Token(self.token_arg()));
                self.advance();
            }
            args.push(TacticArg::Seq(self.parse_tactic_seq()?));
        } else {
            if listed(TERM_TACTICS, &name) {
                if let Some(terms) = self.try_term_args(&name) {
                    args.extend(terms);
                }
            }
            let mut scan = Scan {
                name: name.clone(),
                depth: 0,
                binders: Vec::new(),
                binder_seen: false,
                notation_depth: 0,
                seen_with: false,
                closers: Vec::new(),
            };
            self.scan_tactic_args(&mut scan, &mut args)?;
        }
        Ok(self.finish_node(
            first,
            TacticKind::Call(TacticCall {
                name,
                name_span: name_token.span.clone(),
                args,
            }),
        ))
    }

    /// The terms of a tactic that takes terms, when the term parser reads them up to the end of
    /// the tactic (or up to a keyword that continues it: `at`, `using`, `with`). Otherwise the
    /// position is restored and `None` returned: the arguments are then kept as tokens.
    fn try_term_args(&mut self, name: &str) -> Option<Vec<TacticArg>> {
        let pos0 = self.pos;
        let amb0 = self.ambiguities.len();
        let list = listed(TERM_LIST_TACTICS, name);
        let mut out = Vec::new();
        let ok = loop {
            if !self.can_start_expr() {
                break false;
            }
            match self.parse_expr() {
                Ok(term) => out.push(TacticArg::Term(term)),
                Err(_) => break false,
            }
            if list && self.check(&TokenKind::Comma) {
                out.push(TacticArg::Token(self.token_arg()));
                self.advance();
                continue;
            }
            break self.term_tactic_may_end_here(name);
        };
        if ok {
            Some(out)
        } else {
            self.pos = pos0;
            self.ambiguities.truncate(amb0);
            None
        }
    }

    /// Whether the tactic `name` can end at the current token after its term, or continue with a
    /// keyword (`at`, `using`, `generalizing`, `with`).
    fn term_tactic_may_end_here(&mut self, name: &str) -> bool {
        let continues = match &self.current().kind {
            TokenKind::Ident(word) => listed(RESERVED_WORDS, word),
            TokenKind::With => true,
            _ => false,
        };
        if continues {
            return true;
        }
        let mut scan = Scan {
            name: name.to_string(),
            depth: 0,
            binders: Vec::new(),
            binder_seen: false,
            notation_depth: 0,
            seen_with: false,
            closers: Vec::new(),
        };
        self.tactic_ends_here(&mut scan)
    }

    /// Whether the tactic being scanned ends at the current token (at the top level of the
    /// tactic). See the module documentation.
    fn tactic_ends_here(&mut self, scan: &mut Scan) -> bool {
        if self.is_eof() || self.at_then_combinator() {
            return true;
        }
        let kind = self.current().kind.clone();
        let ends = match kind {
            TokenKind::Semicolon
            | TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::RBrace
            | TokenKind::RAngle
            | TokenKind::RStrictBrace
            | TokenKind::Then
            | TokenKind::Else
            | TokenKind::Where => true,
            TokenKind::Comma => {
                !(scan.binder_open()
                    || scan.notation_depth > 0
                    || listed(COMMA_TACTICS, &scan.name))
            }
            TokenKind::Colon => !(scan.binder_seen || listed(COLON_TACTICS, &scan.name)),
            TokenKind::Bar => self.bar_ends_args(scan),
            _ => false,
        };
        if ends {
            return true;
        }
        if self.linebreak_before() && self.is_decl_start() {
            return true;
        }
        self.layout_ends_tactic()
    }

    /// Whether a `|` at the top level of the tactic ends it.
    fn bar_ends_args(&self, scan: &Scan) -> bool {
        if listed(PATTERN_BAR_TACTICS, &scan.name) || scan.binder_seen {
            return false;
        }
        if listed(ALT_TACTICS, &scan.name) && scan.seen_with {
            // The alternatives are read by the scan itself.
            return false;
        }
        self.bar_ends_tactic || self.bar_starts_alternative()
    }

    /// Whether the `|` at the current token starts an alternative `| … => …`: a `=>` follows
    /// at the top level before anything that ends the tactic.
    fn bar_starts_alternative(&self) -> bool {
        let mut depth = 0usize;
        let mut i = self.pos + 1;
        loop {
            let tok = self.token_at(i);
            match tok.kind {
                TokenKind::Eof | TokenKind::Semicolon => return false,
                TokenKind::FatArrow if depth == 0 => return true,
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::LAngle
                | TokenKind::LStrictBrace => depth += 1,
                TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
                | TokenKind::RAngle
                | TokenKind::RStrictBrace => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                TokenKind::Lt if depth == 0 && self.then_combinator_at(i) => return false,
                _ => {}
            }
            i += 1;
        }
    }

    /// Read the arguments of the tactic `scan.name` up to its end.
    fn scan_tactic_args(
        &mut self,
        scan: &mut Scan,
        args: &mut Vec<TacticArg>,
    ) -> Result<(), ParseError> {
        loop {
            if scan.depth > 0 && self.current().kind == TokenKind::Eof {
                return Err(self.unclosed_bracket(scan));
            }
            if self.is_eof() {
                return Ok(());
            }
            let kind = self.current().kind.clone();
            // The error of a literal (an unterminated string, a bad escape, …): Lean's command
            // does not parse there, and no tactic reads past it.
            if let TokenKind::Error(msg) = &kind {
                if crate::lexer::read::is_literal_error_message(msg) {
                    return Err(crate::error_impl::other_error(
                        msg.clone(),
                        self.current().span.clone(),
                    ));
                }
            }
            // `/--` and `/-!` start a command: no term reads them (Lean: "unexpected token
            // '/--'; expected ')' …" inside an open bracket).
            if matches!(kind, TokenKind::DocComment(_)) {
                return match scan.depth {
                    0 => Ok(()),
                    _ => Err(self.unclosed_bracket(scan)),
                };
            }
            // Lean 4 has no tactic-level `<|>`: after a tactic that has read no argument
            // (`skip <|> …`, `fail <|> …`) it is the end of the tactic (Lean then reports
            // "unexpected token '<|>'"). After an argument it is the term-level `<|>` of that
            // argument (`exact hp <|> trivial` is one `exact` in Lean too).
            if scan.depth == 0 && args.is_empty() && self.orelse_combinator_at(self.pos) {
                return Ok(());
            }
            if scan.depth == 0 {
                // Alternatives `with | lhs => rhs`: the first `|` may stand anywhere (Lean:
                // `withPosition` at the first alternative).
                if kind == TokenKind::Bar && self.alternatives_follow(scan) {
                    return self.parse_tactic_alternatives(args);
                }
                // The separator of the innermost open binder notation belongs to its term and
                // closes its binders.
                let closes = match scan.binders.last() {
                    Some(BinderEnd::FatArrow) => kind == TokenKind::FatArrow,
                    Some(BinderEnd::Comma) => kind == TokenKind::Comma && scan.notation_depth == 0,
                    Some(BinderEnd::Never) | None => false,
                };
                if closes {
                    scan.binders.pop();
                    args.push(TacticArg::Token(self.token_arg()));
                    self.advance();
                    continue;
                }
                if self.tactic_ends_here(scan) {
                    return Ok(());
                }
                match kind {
                    TokenKind::FatArrow if listed(ARROW_SEQ_TACTICS, &scan.name) => {
                        args.push(TacticArg::Token(self.token_arg()));
                        self.advance();
                        args.push(TacticArg::Seq(self.parse_tactic_seq()?));
                        return Ok(());
                    }
                    TokenKind::In if listed(IN_SEQ_TACTICS, &scan.name) => {
                        args.push(TacticArg::Token(self.token_arg()));
                        self.advance();
                        args.push(TacticArg::Seq(self.parse_tactic_seq()?));
                        return Ok(());
                    }
                    TokenKind::With => scan.seen_with = true,
                    _ => {}
                }
                if let Some(end) = self.opens_binder() {
                    scan.binders.push(end);
                    scan.binder_seen = true;
                }
            } else if self.linebreak_before() && self.is_decl_start() {
                // An unclosed bracket does not swallow the next declaration: the command is
                // broken at its first token, where Lean reports the missing bracket ("unexpected
                // token 'theorem'; expected ')' …", `tui-r3-parse-work/p4b/`).
                return Err(self.unclosed_bracket(scan));
            }
            match kind {
                // Tactic `show t` is `"show " term`, and `by` (leading precedence) is no argument
                // of an application: `show p by tac` ends at `p` (Lean: "unexpected token 'by'").
                TokenKind::By
                    if scan.depth == 0
                        && scan.name == "show"
                        && args.last().is_some_and(ends_a_term) =>
                {
                    return Ok(());
                }
                TokenKind::By => {
                    let block = self.nested_block(scan.depth)?;
                    args.push(TacticArg::By(Box::new(block)));
                    continue;
                }
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::LAngle
                | TokenKind::LStrictBrace => {
                    scan.depth += 1;
                    scan.closers.push(closer_of(&kind));
                }
                TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
                | TokenKind::RAngle
                | TokenKind::RStrictBrace => {
                    scan.depth = scan.depth.saturating_sub(1);
                    scan.closers.pop();
                }
                _ => {}
            }
            let text = self.token_text(self.current());
            if NOTATION_OPENERS.contains(&text.as_str()) {
                scan.notation_depth += 1;
            } else if NOTATION_CLOSERS.contains(&text.as_str()) {
                scan.notation_depth = scan.notation_depth.saturating_sub(1);
            }
            args.push(TacticArg::Token(self.token_arg()));
            self.advance();
        }
    }

    /// The error at the current token where a bracket of the tactic is still open: the command
    /// does not parse there (absolute position, as Lean reports it).
    fn unclosed_bracket(&self, scan: &Scan) -> ParseError {
        let expected = scan
            .closers
            .last()
            .map_or_else(|| "closing bracket".to_string(), |k| format!("{k}"));
        ParseError::unexpected(
            vec![expected],
            self.current().kind.clone(),
            self.current().span.clone(),
        )
    }

    /// Whether the current token opens a binder notation of a term, and what closes its binders.
    fn opens_binder(&self) -> Option<BinderEnd> {
        let lambda = |p: &Self| {
            if p.peek().kind == TokenKind::Bar {
                BinderEnd::Never
            } else {
                BinderEnd::FatArrow
            }
        };
        match &self.current().kind {
            TokenKind::Fun => Some(lambda(self)),
            TokenKind::Match => Some(BinderEnd::Never),
            TokenKind::Forall | TokenKind::Exists => Some(BinderEnd::Comma),
            TokenKind::Ident(s) | TokenKind::Symbol(s) if s == "λ" => Some(lambda(self)),
            TokenKind::Ident(s) | TokenKind::Symbol(s) if s.starts_with(BINDER_HEADS) => {
                Some(BinderEnd::Comma)
            }
            TokenKind::Error(_) if self.token_text(self.current()).starts_with(BINDER_HEADS) => {
                Some(BinderEnd::Comma)
            }
            _ => None,
        }
    }

    /// Whether the `|` at the current token starts the alternatives of the tactic: after `with`
    /// for `cases`, `induction`, `match`, `fun_induction`, `fun_cases`, right after the name for
    /// `intro`, and a `=>` follows.
    fn alternatives_follow(&self, scan: &Scan) -> bool {
        let takes = (listed(ALT_TACTICS, &scan.name) && scan.seen_with)
            || (scan.name == "intro" && self.previous_is_name_of(scan));
        takes && self.bar_starts_alternative()
    }

    /// Whether the previous token is the tactic's name (for `intro | …`).
    fn previous_is_name_of(&self, scan: &Scan) -> bool {
        let prev = self.token_at(self.pos.saturating_sub(1));
        matches!(&prev.kind, TokenKind::Ident(name) if *name == scan.name)
    }

    /// The alternatives `| lhs => rhs` (Lean's `inductionAlts` / `matchAlts`:
    /// `withPosition((colGe alt)+)`): the first `|` sets the column the others may not be left
    /// of.
    fn parse_tactic_alternatives(&mut self, args: &mut Vec<TacticArg>) -> Result<(), ParseError> {
        let alt_col = self.current().span.column;
        while self.check(&TokenKind::Bar)
            && self.current().span.column >= alt_col
            && self.bar_starts_alternative()
        {
            let alt = self.parse_tactic_alternative()?;
            args.push(TacticArg::Alt(alt));
        }
        Ok(())
    }

    /// One alternative `| lhs => rhs`; the rhs is Lean's `matchRhs`.
    fn parse_tactic_alternative(&mut self) -> Result<TacticAlt, ParseError> {
        let first = self.pos;
        self.expect(TokenKind::Bar)?;
        let mut lhs = Vec::new();
        let mut depth = 0usize;
        loop {
            let kind = self.current().kind.clone();
            match kind {
                TokenKind::FatArrow if depth == 0 => break,
                TokenKind::Eof => return Err(self.fail_here("`=>` of an alternative")),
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
            lhs.push(self.token_arg());
            self.advance();
        }
        self.advance();
        let rhs = match self.parse_rhs_hole() {
            Some(hole) => AltRhs::Hole(hole),
            None => {
                let layout = super::LayoutState {
                    bar_ends_tactic: true,
                    ..self.layout()
                };
                AltRhs::Tactics(self.with_layout(layout, |p| p.parse_tactic_seq())?)
            }
        };
        let span = self.span_of_tokens(first, self.pos.saturating_sub(1).max(first));
        let bytes = self.byte_range(&span);
        Ok(TacticAlt {
            span,
            bytes,
            lhs,
            rhs,
        })
    }
}

/// The closing token of the opening bracket `open`.
fn closer_of(open: &TokenKind) -> TokenKind {
    match open {
        TokenKind::LBracket => TokenKind::RBracket,
        TokenKind::LBrace => TokenKind::RBrace,
        TokenKind::LAngle => TokenKind::RAngle,
        TokenKind::LStrictBrace => TokenKind::RStrictBrace,
        _ => TokenKind::RParen,
    }
}
