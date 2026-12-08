//! The reader of notation commands (D4): one command's text, as Lean's
//! source has it, to a [`ReadCommand`].
//!
//! ```text
//! [/-- doc -/] [@[attrs]] [scoped | scoped[NS] | local]
//!   (infix | infixl | infixr | prefix | postfix)[:prec] [(name := n)] [(priority := p)] atom => f
//!   notation[:prec] [(name := n)] [(priority := p)] item+ => rhs
//! atom := "text" | unicode("text", "ascii"[, preserveForPP])
//! item := atom | ident[:prec]
//! prec := num | max | arg | lead | min | min1 | (prec ((+|-) prec)*)
//! ```
//!
//! The translation of the mixfix commands and the default precedences are
//! Lean's (`Lean/Elab/Mixfix.lean`, `Lean/Elab/Syntax.lean`): `infixl:p` is
//! `lhs:p op rhs:(p+1)`, `infix:p` is `lhs:(p+1) op rhs:(p+1)`, `infixr:p` is
//! `lhs:(p+1) op rhs:p`, `prefix:p` is `op arg:p`, `postfix:p` is `arg:p op`;
//! a placeholder without a precedence is `0`; a notation without one is
//! `max` when its first and last items are atoms and `lead` otherwise.
//!
//! Commands of the other notation-like kinds (`syntax`, `macro`, `elab`,
//! `binder_predicate`, `notation3`, …) are recognised and answered with
//! [`NotationError::Unsupported`]; a later stage adds them as further
//! [`ReadCommand`] variants. The reader never panics and never accepts a
//! command silently.
//!
//! The reader has its own small scanner: it must not use the crate's lexer,
//! because the core environment the lexer depends on is itself built by
//! reading commands.

use std::sync::Arc;

use super::types::{
    prec, prio, Atom, Expansion, NotationDef, NotationError, NotationItem, NotationKind,
    NotationScope, Origin, ReadCommand,
};

/// Command keywords that are notation-like but not read yet, with the reason.
const UNSUPPORTED_KINDS: &[(&str, &str)] = &[
    ("syntax", "`syntax` commands are read in a later stage"),
    ("macro", "`macro` commands are read in a later stage"),
    ("elab", "`elab` commands are read in a later stage"),
    (
        "binder_predicate",
        "binder predicates are read in a later stage",
    ),
    (
        "notation3",
        "`notation3` (Mathlib's binder notations) is read in a later stage",
    ),
    (
        "macro_rules",
        "`macro_rules` only adds expansions, no syntax",
    ),
    (
        "elab_rules",
        "`elab_rules` only adds elaborators, no syntax",
    ),
    (
        "declare_syntax_cat",
        "syntax categories are read in a later stage",
    ),
    ("syntax_cat", "syntax categories are read in a later stage"),
];

/// Read one command.
pub fn read_command(text: &str, origin: Origin) -> Result<ReadCommand, NotationError> {
    let mut sc = Scanner::new(text);
    sc.skip_trivia();
    if sc.rest().starts_with("/--") {
        sc.skip_block_comment()?;
        sc.skip_trivia();
    }
    if sc.rest().starts_with("@[") {
        sc.skip_attributes()?;
        sc.skip_trivia();
    }
    let mut word = sc.word().ok_or_else(|| {
        NotationError::malformed(format!("expected a command, found `{}`", sc.excerpt()))
    })?;
    let mut scope = NotationScope::Global;
    if word == "scoped" {
        // Mathlib's `scoped[NS]`, also written `scoped [NS]`.
        sc.skip_trivia();
        if sc.rest().starts_with('[') {
            sc.bump(1);
            sc.skip_trivia();
            let ns = sc
                .ident()
                .ok_or_else(|| NotationError::malformed("expected a namespace after `scoped[`"))?;
            sc.skip_trivia();
            sc.expect("]")?;
            scope = NotationScope::Scoped(Some(ns));
        } else {
            scope = NotationScope::Scoped(None);
        }
        sc.skip_trivia();
        word = sc
            .word()
            .ok_or_else(|| NotationError::malformed("expected a command after `scoped`"))?;
    } else if word == "local" {
        scope = NotationScope::Local;
        sc.skip_trivia();
        word = sc
            .word()
            .ok_or_else(|| NotationError::malformed("expected a command after `local`"))?;
    }
    let kind = match word.as_str() {
        "infixl" => NotationKind::Infixl,
        "infix" => NotationKind::Infix,
        "infixr" => NotationKind::Infixr,
        "prefix" => NotationKind::Prefix,
        "postfix" => NotationKind::Postfix,
        "notation" => NotationKind::Notation,
        other => {
            return Err(match UNSUPPORTED_KINDS.iter().find(|(k, _)| *k == other) {
                Some((k, reason)) => NotationError::unsupported(k, reason),
                None => NotationError::malformed(format!("`{other}` is not a notation command")),
            })
        }
    };
    let keyword = kind.keyword();
    // `:prec` directly after the keyword.
    let explicit_prec = if sc.rest().starts_with(':') {
        sc.bump(1);
        // Lean's `precedence` is `":" >> precedenceParser`: whitespace may
        // follow the colon (`infixl: 50`, Mathlib/Tactic/Tauto.lean)
        sc.skip_trivia();
        Some(sc.prec_atom()?)
    } else {
        None
    };
    if kind.is_mixfix() && explicit_prec.is_none() {
        return Err(NotationError::malformed(format!(
            "`{keyword}` needs a precedence (`{keyword}:p`)"
        )));
    }
    // Lean: `optNamedName >> optNamedPrio`, each at most once and the name
    // first; `(priority := p) (name := n)` is an error.
    let mut name = None;
    let mut priority = prio::DEFAULT;
    sc.skip_trivia();
    let rest = sc.rest();
    if let Some(after) = option_prefix(rest, "name") {
        sc.bump(rest.len() - after.len());
        sc.skip_trivia();
        name = Some(
            sc.ident()
                .ok_or_else(|| NotationError::malformed("expected a name after `(name :=`"))?,
        );
        sc.skip_trivia();
        sc.expect(")")?;
    }
    sc.skip_trivia();
    let rest = sc.rest();
    if let Some(after) = option_prefix(rest, "priority") {
        sc.bump(rest.len() - after.len());
        sc.skip_trivia();
        priority = sc.prio_expr()?;
        sc.skip_trivia();
        sc.expect(")")?;
    }
    sc.skip_trivia();
    let rest = sc.rest();
    if option_prefix(rest, "name").is_some() || option_prefix(rest, "priority").is_some() {
        return Err(NotationError::malformed(
            "the options of a notation command are `(name := n)` then `(priority := p)`, \
             each at most once",
        ));
    }
    let mut raw_items = Vec::new();
    loop {
        sc.skip_trivia();
        if sc.rest().starts_with("=>") {
            sc.bump(2);
            break;
        }
        if sc.at_end() {
            return Err(NotationError::malformed("expected `=>`"));
        }
        raw_items.push(sc.item()?);
    }
    let rhs = sc.rest().trim().to_string();
    if rhs.is_empty() {
        return Err(NotationError::malformed("expected a term after `=>`"));
    }
    let (items, prec_value, expansion) = if kind.is_mixfix() {
        let p = explicit_prec.unwrap_or(prec::MAX);
        let atom = match raw_items.as_slice() {
            [RawItem::Atom(atom)] => atom.clone(),
            _ => {
                return Err(NotationError::malformed(format!(
                    "`{keyword}` takes exactly one atom"
                )))
            }
        };
        let term = |name: &str, prec: u32| NotationItem::Term {
            name: name.to_string(),
            prec,
        };
        let items = match kind {
            NotationKind::Infixl => {
                vec![term("lhs", p), NotationItem::Atom(atom), term("rhs", p + 1)]
            }
            NotationKind::Infix => {
                vec![
                    term("lhs", p + 1),
                    NotationItem::Atom(atom),
                    term("rhs", p + 1),
                ]
            }
            NotationKind::Infixr => {
                vec![term("lhs", p + 1), NotationItem::Atom(atom), term("rhs", p)]
            }
            NotationKind::Prefix => vec![NotationItem::Atom(atom), term("arg", p)],
            NotationKind::Postfix | NotationKind::Notation => {
                vec![term("arg", p), NotationItem::Atom(atom)]
            }
        };
        (items, p, Expansion::Apply(rhs))
    } else {
        let items: Vec<NotationItem> = raw_items
            .into_iter()
            .map(|item| match item {
                RawItem::Atom(atom) => NotationItem::Atom(atom),
                RawItem::Ident(name, prec) => NotationItem::Term {
                    name,
                    prec: prec.unwrap_or(0),
                },
            })
            .collect();
        let atom_like = matches!(items.first(), Some(NotationItem::Atom(_)))
            && matches!(items.last(), Some(NotationItem::Atom(_)));
        let default = if atom_like { prec::MAX } else { prec::LEAD };
        (
            items,
            explicit_prec.unwrap_or(default),
            Expansion::Term(rhs),
        )
    };
    check_shape(&items)?;
    Ok(ReadCommand::Notation(Arc::new(NotationDef::new(
        name, kind, prec_value, items, expansion, priority, scope, origin,
    ))))
}

/// The shapes the tables can index: a leading notation starts with an atom;
/// a trailing one has an atom right after the left operand.
fn check_shape(items: &[NotationItem]) -> Result<(), NotationError> {
    match items {
        [] => Err(NotationError::malformed(
            "a notation needs at least one item",
        )),
        [NotationItem::Term { .. }] => Err(NotationError::malformed(
            "a notation that is a single placeholder is atomic left recursion",
        )),
        [NotationItem::Term { .. }, NotationItem::Term { .. }, ..] => {
            Err(NotationError::unsupported(
                "notation",
                "a trailing notation whose second item is not an atom (Lean keeps it unindexed)",
            ))
        }
        _ => Ok(()),
    }
}

/// `(key :=` at the start of `rest`, returning what follows `:=`.
fn option_prefix<'a>(rest: &'a str, key: &str) -> Option<&'a str> {
    let after = rest.strip_prefix('(')?.trim_start();
    let after = after.strip_prefix(key)?.trim_start();
    after.strip_prefix(":=")
}

/// An item as written.
#[derive(Clone, Debug)]
enum RawItem {
    Atom(Atom),
    Ident(String, Option<u32>),
}

/// A cursor over the command text.
struct Scanner<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Scanner<'a> {
    fn new(text: &'a str) -> Self {
        Scanner { text, pos: 0 }
    }
    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }
    fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }
    fn excerpt(&self) -> String {
        self.rest().chars().take(24).collect()
    }
    fn bump(&mut self, bytes: usize) {
        self.pos = (self.pos + bytes).min(self.text.len());
    }
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }
    fn expect(&mut self, s: &str) -> Result<(), NotationError> {
        if self.rest().starts_with(s) {
            self.bump(s.len());
            Ok(())
        } else {
            Err(NotationError::malformed(format!(
                "expected `{s}`, found `{}`",
                self.excerpt()
            )))
        }
    }
    /// Skip whitespace, line comments and (non-doc) block comments.
    fn skip_trivia(&mut self) {
        loop {
            let rest = self.rest();
            let trimmed = rest.trim_start();
            self.bump(rest.len() - trimmed.len());
            let rest = self.rest();
            if rest.starts_with("--") {
                let end = rest.find('\n').unwrap_or(rest.len());
                self.bump(end);
            } else if rest.starts_with("/-") && !rest.starts_with("/--") && !rest.starts_with("/-!")
            {
                if self.skip_block_comment().is_err() {
                    self.pos = self.text.len();
                }
            } else {
                break;
            }
        }
    }
    /// Skip a (possibly nested) block comment starting here.
    fn skip_block_comment(&mut self) -> Result<(), NotationError> {
        self.bump(2);
        let mut depth = 1usize;
        while depth > 0 {
            let rest = self.rest();
            if rest.is_empty() {
                return Err(NotationError::malformed("unterminated comment"));
            }
            if rest.starts_with("/-") {
                depth += 1;
                self.bump(2);
            } else if rest.starts_with("-/") {
                depth -= 1;
                self.bump(2);
            } else {
                let len = rest.chars().next().map_or(1, char::len_utf8);
                self.bump(len);
            }
        }
        Ok(())
    }
    /// Skip `@[ … ]` (brackets and string literals balanced).
    fn skip_attributes(&mut self) -> Result<(), NotationError> {
        self.bump(2);
        let mut depth = 1usize;
        while depth > 0 {
            match self.peek() {
                None => return Err(NotationError::malformed("unterminated attribute list")),
                Some('[') => {
                    depth += 1;
                    self.bump(1);
                }
                Some(']') => {
                    depth -= 1;
                    self.bump(1);
                }
                Some('"') => {
                    self.string()?;
                }
                Some(c) => self.bump(c.len_utf8()),
            }
        }
        Ok(())
    }
    /// An alphanumeric word (keywords: `infixl`, `scoped`, `binder_predicate`, …).
    fn word(&mut self) -> Option<String> {
        let rest = self.rest();
        let len: usize = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .map(char::len_utf8)
            .sum();
        if len == 0 {
            return None;
        }
        self.bump(len);
        Some(rest[..len].to_string())
    }
    /// A (possibly dotted, possibly `«»`-quoted) identifier.
    fn ident(&mut self) -> Option<String> {
        let start = self.pos;
        loop {
            if self.peek() == Some('\u{ab}') {
                let rest = self.rest();
                let close = rest.find('\u{bb}')?;
                self.bump(close + '\u{bb}'.len_utf8());
            } else {
                let rest = self.rest();
                let mut chars = rest.chars();
                let first = chars.next()?;
                if !(first.is_alphabetic() || first == '_') {
                    break;
                }
                let len: usize = rest
                    .chars()
                    .take_while(|c| {
                        c.is_alphanumeric() || *c == '_' || *c == '\'' || *c == '!' || *c == '?'
                    })
                    .map(char::len_utf8)
                    .sum();
                self.bump(len);
            }
            let rest = self.rest();
            let mut chars = rest.chars();
            let continues = chars.next() == Some('.')
                && chars
                    .next()
                    .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '\u{ab}');
            if continues {
                self.bump(1);
            } else {
                break;
            }
        }
        if self.pos == start {
            None
        } else {
            Some(self.text[start..self.pos].to_string())
        }
    }
    /// A Lean string literal, decoded.
    fn string(&mut self) -> Result<String, NotationError> {
        self.expect("\"")?;
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(NotationError::malformed("unterminated string literal"));
            };
            self.bump(c.len_utf8());
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let Some(e) = self.peek() else {
                        return Err(NotationError::malformed("unterminated string literal"));
                    };
                    self.bump(e.len_utf8());
                    match e {
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        '\'' => out.push('\''),
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'x' => out.push(self.hex_char(2)?),
                        'u' => out.push(self.hex_char(4)?),
                        '\n' => {
                            let rest = self.rest();
                            let trimmed = rest.trim_start();
                            self.bump(rest.len() - trimmed.len());
                        }
                        other => {
                            return Err(NotationError::malformed(format!(
                                "invalid escape `\\{other}` in a string literal"
                            )))
                        }
                    }
                }
                other => out.push(other),
            }
        }
    }
    fn hex_char(&mut self, digits: usize) -> Result<char, NotationError> {
        let rest = self.rest();
        let hex: String = rest.chars().take(digits).collect();
        if hex.chars().count() != digits {
            return Err(NotationError::malformed("truncated escape"));
        }
        let code = u32::from_str_radix(&hex, 16)
            .map_err(|_| NotationError::malformed("invalid hexadecimal escape"))?;
        self.bump(hex.len());
        char::from_u32(code).ok_or_else(|| NotationError::malformed("invalid character escape"))
    }
    /// An item of a notation (or the atom of a mixfix command).
    fn item(&mut self) -> Result<RawItem, NotationError> {
        let rest = self.rest();
        if rest.starts_with('"') {
            let s = self.string()?;
            check_atom(&s)?;
            return Ok(RawItem::Atom(Atom::new(&s)));
        }
        if rest.starts_with("unicode(") {
            self.bump("unicode(".len());
            self.skip_trivia();
            let main = self.string()?;
            self.skip_trivia();
            self.expect(",")?;
            self.skip_trivia();
            let ascii = self.string()?;
            self.skip_trivia();
            if self.rest().starts_with(',') {
                self.bump(1);
                self.skip_trivia();
                if self.word().as_deref() != Some("preserveForPP") {
                    return Err(NotationError::malformed("expected `preserveForPP`"));
                }
                self.skip_trivia();
            }
            self.expect(")")?;
            check_atom(&main)?;
            check_atom(&ascii)?;
            return Ok(RawItem::Atom(Atom::with_alternatives(&main, &[&ascii])));
        }
        if let Some(name) = self.ident() {
            let prec = if self.rest().starts_with(':') {
                self.bump(1);
                self.skip_trivia();
                Some(self.prec_atom()?)
            } else {
                None
            };
            return Ok(RawItem::Ident(name, prec));
        }
        Err(NotationError::malformed(format!(
            "unexpected `{}` in the items of a notation",
            self.excerpt()
        )))
    }
    /// `num | max | arg | lead | min | min1 | (expr)`.
    fn prec_atom(&mut self) -> Result<u32, NotationError> {
        if self.rest().starts_with('(') {
            self.bump(1);
            self.skip_trivia();
            let v = self.prec_expr()?;
            self.skip_trivia();
            self.expect(")")?;
            return Ok(v);
        }
        if let Some(n) = self.number() {
            return Ok(n);
        }
        match self.word().as_deref() {
            Some("max") => Ok(prec::MAX),
            Some("arg") => Ok(prec::ARG),
            Some("lead") => Ok(prec::LEAD),
            Some("min") => Ok(prec::MIN),
            Some("min1") => Ok(prec::MIN1),
            Some(other) => Err(NotationError::malformed(format!(
                "unknown precedence `{other}`"
            ))),
            None => Err(NotationError::malformed(format!(
                "expected a precedence, found `{}`",
                self.excerpt()
            ))),
        }
    }
    /// `atom ((+|-) atom)*`.
    fn prec_expr(&mut self) -> Result<u32, NotationError> {
        let mut v = self.prec_atom()?;
        loop {
            self.skip_trivia();
            if self.rest().starts_with('+') {
                self.bump(1);
                self.skip_trivia();
                v = v.saturating_add(self.prec_atom()?);
            } else if self.rest().starts_with('-') {
                self.bump(1);
                self.skip_trivia();
                v = v.saturating_sub(self.prec_atom()?);
            } else {
                return Ok(v);
            }
        }
    }
    /// `default | low | mid | high | num`, with `+` / `-`.
    fn prio_expr(&mut self) -> Result<u32, NotationError> {
        let mut v = self.prio_atom()?;
        loop {
            self.skip_trivia();
            if self.rest().starts_with('+') {
                self.bump(1);
                self.skip_trivia();
                v = v.saturating_add(self.prio_atom()?);
            } else if self.rest().starts_with('-') {
                self.bump(1);
                self.skip_trivia();
                v = v.saturating_sub(self.prio_atom()?);
            } else {
                return Ok(v);
            }
        }
    }
    fn prio_atom(&mut self) -> Result<u32, NotationError> {
        if self.rest().starts_with('(') {
            self.bump(1);
            self.skip_trivia();
            let v = self.prio_expr()?;
            self.skip_trivia();
            self.expect(")")?;
            return Ok(v);
        }
        if let Some(n) = self.number() {
            return Ok(n);
        }
        match self.word().as_deref() {
            Some("default") => Ok(prio::DEFAULT),
            Some("low") => Ok(prio::LOW),
            Some("mid") => Ok(prio::MID),
            Some("high") => Ok(prio::HIGH),
            Some(other) => Err(NotationError::malformed(format!(
                "unknown priority `{other}`"
            ))),
            None => Err(NotationError::malformed("expected a priority")),
        }
    }
    fn number(&mut self) -> Option<u32> {
        let rest = self.rest();
        let len = rest.chars().take_while(char::is_ascii_digit).count();
        if len == 0 {
            return None;
        }
        let n = rest[..len].parse().ok()?;
        self.bump(len);
        Some(n)
    }
}

/// Lean's `isValidAtom` (`Lean/Elab/Syntax.lean`): an atom, trimmed of
/// ASCII whitespace, is not empty, does not start like a character literal
/// (unless with `''`), a string, an escaped identifier, a name literal or a
/// number, and has no whitespace inside.
fn check_atom(atom: &str) -> Result<(), NotationError> {
    use crate::lexer::read::{is_id_begin_escape, is_id_first};
    let s = atom.trim_matches(|c: char| c.is_ascii_whitespace());
    let mut chars = s.chars();
    let valid = match chars.next() {
        None => false,
        Some(first) => {
            let second = chars.next();
            (first != '\'' || s.starts_with("''"))
                && first != '"'
                && !is_id_begin_escape(first)
                && !(first == '`' && second.is_none_or(|c| is_id_first(c) || is_id_begin_escape(c)))
                && !first.is_ascii_digit()
                && !s.chars().any(char::is_whitespace)
        }
    };
    if valid {
        Ok(())
    } else {
        Err(NotationError::malformed(format!("invalid atom \"{atom}\"")))
    }
}
