//! Extraction of declaration statements from Lean 4 source text.
//!
//! The harness measures *statements*. For every declaration command of a
//! Lean 4 file it takes the keyword, the name, the binders and the type, and
//! puts `sorry` in place of the body:
//!
//! - comments are ignored, so text inside a comment is never a declaration
//!   and a comment inside a declaration is not part of the statement;
//! - attributes (`@[simp]`) and modifiers (`private`, `protected`,
//!   `noncomputable`, …) in front of the keyword are skipped;
//! - the statement ends at the declaration's own `:=` (not at the `:=` of a
//!   `let` or `have` inside the type), at `where`, or at the first
//!   pattern-matching alternative;
//! - a line break that ends the value of a `let` or `have` inside the type is
//!   kept as `;`, because joining the lines with a space would merge the
//!   value and the body.
//!
//! A `structure`, `class` or `inductive` keeps its fields or constructors,
//! and an `alias` is kept whole; see [`super::extract_blocks`].

use super::extract_blocks::{command_lines, inductive_text, joined, structure_text};
use super::scan::{first_word, is_closer, is_opener, top_level_assign};

/// Lines of one declaration the scanner reads before it gives up.
const MAX_STATEMENT_LINES: usize = 2000;

/// Lines an attribute list may span.
const MAX_ATTRIBUTE_LINES: usize = 400;

/// Words that may stand between the attributes and the keyword.
const MODIFIERS: [&str; 10] = [
    "private",
    "protected",
    "noncomputable",
    "nonrec",
    "unsafe",
    "partial",
    "public",
    "meta",
    "scoped",
    "local",
];

/// The command keyword of a declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum DeclKind {
    Theorem,
    Lemma,
    Def,
    Abbrev,
    Axiom,
    Opaque,
    Instance,
    Example,
    Structure,
    Class,
    Inductive,
    Alias,
}

impl DeclKind {
    /// Every kind, in the order the reports list them.
    pub(super) const ALL: [DeclKind; 12] = [
        DeclKind::Theorem,
        DeclKind::Lemma,
        DeclKind::Def,
        DeclKind::Abbrev,
        DeclKind::Axiom,
        DeclKind::Opaque,
        DeclKind::Instance,
        DeclKind::Example,
        DeclKind::Structure,
        DeclKind::Class,
        DeclKind::Inductive,
        DeclKind::Alias,
    ];

    /// The Lean 4 keyword.
    pub(super) fn keyword(self) -> &'static str {
        match self {
            DeclKind::Theorem => "theorem",
            DeclKind::Lemma => "lemma",
            DeclKind::Def => "def",
            DeclKind::Abbrev => "abbrev",
            DeclKind::Axiom => "axiom",
            DeclKind::Opaque => "opaque",
            DeclKind::Instance => "instance",
            DeclKind::Example => "example",
            DeclKind::Structure => "structure",
            DeclKind::Class => "class",
            DeclKind::Inductive => "inductive",
            DeclKind::Alias => "alias",
        }
    }

    fn from_keyword(word: &str) -> Option<DeclKind> {
        DeclKind::ALL.into_iter().find(|k| k.keyword() == word)
    }
}

/// A declaration found in a Lean 4 file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ExtractedDecl {
    pub(super) kind: DeclKind,
    /// The declaration on one line. A statement — keyword, name, binders and
    /// type — is followed by `:= sorry` when the declaration has a body.
    pub(super) text: String,
}

/// Replace every comment of `content` by spaces.
///
/// Line breaks and columns are kept, so the indentation rules of the
/// statement scanner still apply. Block comments nest; `--` and `/-` inside a
/// string literal are not comments.
pub(super) fn blank_comments(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    let mut out = String::with_capacity(content.len());
    let mut depth = 0usize;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if depth > 0 {
            if c == '/' && next == Some('-') {
                depth += 1;
                out.push_str("  ");
                i += 2;
            } else if c == '-' && next == Some('/') {
                depth -= 1;
                out.push_str("  ");
                i += 2;
            } else {
                out.push(if c == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            continue;
        }
        match c {
            '/' if next == Some('-') => {
                depth = 1;
                out.push_str("  ");
                i += 2;
            }
            '-' if next == Some('-') => {
                while i < chars.len() && chars[i] != '\n' {
                    out.push(' ');
                    i += 1;
                }
            }
            '\'' if is_quote_char_literal(&chars, i) => {
                let len = if next == Some('\\') { 4 } else { 3 };
                out.extend(&chars[i..i + len]);
                i += len;
            }
            '"' => {
                out.push(c);
                i += 1;
                while i < chars.len() {
                    let d = chars[i];
                    out.push(d);
                    i += 1;
                    if d == '\\' {
                        if let Some(&escaped) = chars.get(i) {
                            out.push(escaped);
                            i += 1;
                        }
                    } else if d == '"' {
                        break;
                    }
                }
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Whether the `'` at `i` opens the character literal `'"'` or `'\"'`, whose
/// double quote must not be read as the start of a string.
fn is_quote_char_literal(chars: &[char], i: usize) -> bool {
    let at = |k: usize| chars.get(i + k).copied();
    (at(1) == Some('"') && at(2) == Some('\''))
        || (at(1) == Some('\\') && at(2) == Some('"') && at(3) == Some('\''))
}

/// Where a declaration keyword was found.
struct Head {
    kind: DeclKind,
    /// Index of the line the keyword is on.
    line: usize,
    /// Byte offset of the keyword in that line.
    offset: usize,
}

/// Recognize a declaration command that starts at column 0 of line `start`.
///
/// Attributes and modifiers are skipped; an attribute list may stand on its
/// own line or span several lines.
fn decl_head(lines: &[&str], start: usize) -> Option<Head> {
    let mut line = start;
    let mut offset = 0usize;
    loop {
        let text = lines.get(line)?;
        let rest = &text[offset..];
        offset += rest.len() - rest.trim_start().len();
        let rest = &text[offset..];
        if rest.is_empty() {
            // The attributes had a line of their own: the keyword follows on
            // the next line, at column 0.
            line += 1;
            offset = 0;
            let next = lines.get(line)?;
            if next.is_empty() || next.starts_with(char::is_whitespace) {
                return None;
            }
            continue;
        }
        if rest.starts_with("@[") {
            (line, offset) = skip_attribute_list(lines, line, offset)?;
            continue;
        }
        let word_len = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let word = &rest[..word_len];
        if MODIFIERS.contains(&word) {
            offset += word_len;
            continue;
        }
        let kind = DeclKind::from_keyword(word)?;
        let after = &rest[word_len..];
        if after.is_empty() || after.starts_with(char::is_whitespace) {
            return Some(Head { kind, line, offset });
        }
        return None;
    }
}

/// Skip the attribute list `@[…]` that starts at `offset` of line `line`.
/// Returns the position after the closing bracket.
fn skip_attribute_list(lines: &[&str], line: usize, offset: usize) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut in_string = false;
    for (index, text) in lines
        .iter()
        .enumerate()
        .skip(line)
        .take(MAX_ATTRIBUTE_LINES)
    {
        let from = if index == line { offset } else { 0 };
        let mut escaped = false;
        for (pos, c) in text[from..].char_indices() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                }
                continue;
            }
            match c {
                '"' => in_string = true,
                '[' => depth += 1,
                ']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some((index, from + pos + 1));
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// A `let` or `have` met in a statement.
#[derive(Clone, Copy)]
struct Binding {
    /// Bracket depth at the keyword.
    depth: usize,
    /// Column of the keyword.
    column: usize,
}

/// Reads the lines of one declaration and finds where the statement ends.
#[derive(Default)]
pub(super) struct StatementScanner {
    depth: usize,
    /// A `:` was seen outside all brackets.
    has_type: bool,
    /// `let` / `have` keywords whose `:=` has not been seen yet.
    pending: Vec<Binding>,
    /// Bindings whose value is being read: the body has not started.
    open: Vec<Binding>,
    /// The statement holds a `match … with` or a `fun` whose alternatives
    /// are being read, so a `|` does not end the statement.
    term_alternatives: bool,
}

impl StatementScanner {
    /// Bracket depth after the lines read so far.
    pub(super) fn depth(&self) -> usize {
        self.depth
    }

    /// Scan one line that starts at column `indent`. Returns the index in
    /// `chars` where the statement ends — at its own `:=`, at `where` or at
    /// a pattern-matching alternative — if it ends on this line.
    pub(super) fn feed(&mut self, indent: usize, chars: &[char]) -> Option<usize> {
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            match c {
                '"' => {
                    i = skip_string(chars, i);
                    continue;
                }
                '\'' if is_char_literal(chars, i) => {
                    i += if chars.get(i + 1) == Some(&'\\') {
                        4
                    } else {
                        3
                    };
                    continue;
                }
                '\u{AB}' => {
                    // «quoted identifier»
                    while i < chars.len() && chars[i] != '\u{BB}' {
                        i += 1;
                    }
                }
                _ if is_opener(c) => self.depth += 1,
                _ if is_closer(c) => {
                    self.depth = self.depth.saturating_sub(1);
                    let depth = self.depth;
                    self.pending.retain(|b| b.depth <= depth);
                    self.open.retain(|b| b.depth <= depth);
                }
                ':' if chars.get(i + 1) == Some(&'=') => {
                    let depth = self.depth;
                    if let Some(at) = self.pending.iter().rposition(|b| b.depth == depth) {
                        let binding = self.pending.remove(at);
                        self.open.push(binding);
                    } else if depth == 0 {
                        return Some(i);
                    }
                    i += 2;
                    continue;
                }
                ':' if chars.get(i + 1) == Some(&':') => {
                    i += 2;
                    continue;
                }
                ':' if self.depth == 0 => self.has_type = true,
                '|' if self.depth == 0 && self.has_type && !self.term_alternatives => {
                    let before: String = chars[..i].iter().collect();
                    if expects_alternatives(&before) {
                        self.term_alternatives = true;
                    } else if starts_alternative(chars, i) {
                        return Some(i);
                    }
                }
                ';' => {
                    if self.open.last().is_some_and(|b| b.depth == self.depth) {
                        self.open.pop();
                    }
                }
                _ if is_word_start(c) => {
                    let end = word_end(chars, i);
                    let word: String = chars[i..end].iter().collect();
                    let ends_word = chars.get(end).is_none_or(|n| n.is_whitespace());
                    match word.as_str() {
                        "let" | "letI" | "have" | "haveI" if ends_word => {
                            self.pending.push(Binding {
                                depth: self.depth,
                                column: indent + i,
                            });
                        }
                        "where" if self.depth == 0 => return Some(i),
                        _ => {}
                    }
                    i = end;
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// Whether a line that starts at column `indent` begins the body of the
    /// innermost open binding.
    ///
    /// Lean ends the value of `let x := v` at a line break when the next
    /// line is not indented beyond the `let` keyword.
    pub(super) fn line_starts_binding_body(&mut self, indent: usize) -> bool {
        match self.open.last() {
            Some(b) if b.depth == self.depth && indent <= b.column => {
                self.open.pop();
                true
            }
            _ => false,
        }
    }
}

/// Whether the `'` at `i` opens a character literal such as `'('` or `'\n'`.
/// A `'` that ends an identifier never gets here: [`word_end`] consumes it.
fn is_char_literal(chars: &[char], i: usize) -> bool {
    let at = |k: usize| chars.get(i + k).copied();
    match at(1) {
        Some('\\') => at(3) == Some('\''),
        Some('\'') | None => false,
        Some(_) => at(2) == Some('\''),
    }
}

fn is_word_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

/// End of the identifier that starts at `i` (dots included: `Foo.bar` is one
/// word, so a component named like a keyword is not read as the keyword).
fn word_end(chars: &[char], i: usize) -> usize {
    let mut end = i;
    while end < chars.len() {
        let c = chars[end];
        if c.is_alphanumeric() || matches!(c, '_' | '\'' | '.' | '!' | '?') {
            end += 1;
        } else {
            break;
        }
    }
    end
}

/// Index after the string literal that starts at `i`.
fn skip_string(chars: &[char], i: usize) -> usize {
    let mut j = i + 1;
    while j < chars.len() {
        match chars[j] {
            '\\' => j += 2,
            '"' => return j + 1,
            _ => j += 1,
        }
    }
    chars.len()
}

/// Whether the text ends with a complete term, so that a following line can
/// start something new. After an operator, a comma or an opening bracket the
/// next line continues the term whatever its indentation.
pub(super) fn ends_with_complete_term(text: &str) -> bool {
    const CLOSERS: &str =
        ")]}\u{27E9}\u{2984}\u{BB}\"'_!?\u{2016}|\u{27EB}\u{230B}\u{2309}\u{27E7}";
    const POSTFIX: &str = "\u{207B}\u{B9}\u{1D9C}\u{1D52}\u{1D56}\u{1D48}\u{2020}\u{207A}\u{2217}\u{1D40}\u{1D34}\u{2E3}\u{208A}\u{2091}";
    match text.trim_end().chars().next_back() {
        Some(c) => c.is_alphanumeric() || CLOSERS.contains(c) || POSTFIX.contains(c),
        None => false,
    }
}

/// Whether the lines from `index` on are pattern-matching alternatives:
/// `| pat => rhs`, possibly with several `| pat` lines sharing one
/// right-hand side. A line such as `|x| ≤ 1 := by simp` is not one.
fn is_match_alternative(lines: &[&str], index: usize) -> bool {
    for line in lines.iter().skip(index) {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            return false;
        }
        match first_top_level_marker(trimmed) {
            Some(Marker::Arrow) => return true,
            Some(Marker::Assign) => return false,
            None => {}
        }
    }
    false
}

/// Whether the `|` at `chars[at]` starts a pattern-matching alternative
/// written on the line of the statement: `… → Q | ⟨a, b⟩ => rhs`.
///
/// The bar of an alternative stands between spaces, and `=>` follows before
/// any `:=`. The bars of `|x|` touch their term.
fn starts_alternative(chars: &[char], at: usize) -> bool {
    let spaced = at > 0
        && chars[at - 1].is_whitespace()
        && chars.get(at + 1).is_some_and(|c| c.is_whitespace());
    if !spaced {
        return false;
    }
    let rest: String = chars[at..].iter().collect();
    matches!(first_top_level_marker(&rest), Some(Marker::Arrow))
}

/// Whether `text` ends with a keyword whose alternatives follow it:
/// `fun | a => b` and `match x with | a => b` are terms, so their bars do
/// not end the statement.
fn expects_alternatives(text: &str) -> bool {
    let text = text.trim_end();
    ["fun", "with", "\u{3BB}"].iter().any(|keyword| {
        text.strip_suffix(keyword).is_some_and(|before| {
            !before.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '\''))
        })
    })
}

enum Marker {
    /// `=>` or `↦`
    Arrow,
    /// `:=`
    Assign,
}

/// The first `=>` / `↦` or `:=` outside brackets in a line that starts with `|`.
///
/// `None` also when a `fun` comes first: the arrow after it is the arrow of
/// that lambda, as in `μ⟦t | m⟧ = fun _ ↦ c`, not of an alternative.
fn first_top_level_marker(trimmed: &str) -> Option<Marker> {
    let chars: Vec<char> = trimmed.chars().collect();
    let mut depth = 0usize;
    let mut i = 1;
    while i < chars.len() {
        let c = chars[i];
        match c {
            _ if is_opener(c) => depth += 1,
            _ if is_closer(c) => depth = depth.saturating_sub(1),
            '=' if depth == 0 && chars.get(i + 1) == Some(&'>') => return Some(Marker::Arrow),
            '\u{21A6}' if depth == 0 => return Some(Marker::Arrow),
            ':' if depth == 0 && chars.get(i + 1) == Some(&'=') => return Some(Marker::Assign),
            '\u{3BB}' if depth == 0 => return None,
            _ if depth == 0 && is_word_start(c) => {
                let end = word_end(&chars, i);
                if chars[i..end] == ['f', 'u', 'n'] {
                    return None;
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Whether a line at column 0 continues the statement above it.
fn continues_at_column_zero(line: &str) -> bool {
    line.starts_with('|') || super::scan::starts_with_word(line, "where")
}

/// Read the statement of the declaration at `head`. Returns the declaration
/// (if it has a statement) and the index of the first line after the header.
fn read_statement(lines: &[&str], head: &Head) -> (Option<ExtractedDecl>, usize) {
    let mut scanner = StatementScanner::default();
    let mut text = String::new();
    let mut index = head.line;
    let mut ended = false;
    while index < lines.len() && index - head.line < MAX_STATEMENT_LINES {
        let line = lines[index];
        let first = index == head.line;
        if !first
            && !line.is_empty()
            && !line.starts_with(char::is_whitespace)
            && !continues_at_column_zero(line)
            && ends_with_complete_term(&text)
        {
            // The next command. (A line at column 0 still belongs to the
            // statement while an operator, a comma or the `:` of the type
            // waits for what follows it.)
            break;
        }
        let content = if first { &line[head.offset..] } else { line };
        let trimmed = content.trim();
        if trimmed.is_empty() {
            index += 1;
            continue;
        }
        let indent = if first {
            line[..head.offset].chars().count()
        } else {
            content.chars().take_while(|c| c.is_whitespace()).count()
        };
        if !first && scanner.depth == 0 && scanner.has_type && trimmed.starts_with('|') {
            if expects_alternatives(&text) {
                scanner.term_alternatives = true;
            } else if !scanner.term_alternatives && is_match_alternative(lines, index) {
                ended = true;
                break;
            }
        }
        if !first && ends_with_complete_term(&text) && scanner.line_starts_binding_body(indent) {
            text.push(';');
        }
        let chars: Vec<char> = trimmed.chars().collect();
        if !text.is_empty() {
            text.push(' ');
        }
        match scanner.feed(indent, &chars) {
            Some(end) => {
                text.extend(&chars[..end]);
                ended = true;
                index += 1;
                break;
            }
            None => text.push_str(trimmed),
        }
        index += 1;
    }
    let statement = text.trim_end();
    let next = index.max(head.line + 1);
    let text = if ended {
        format!("{statement} := sorry")
    } else if scanner.has_type {
        // No body: an `axiom`, or an `opaque` constant without a value.
        statement.to_string()
    } else {
        // Neither a body nor a type: there is no statement to check.
        return (None, next);
    };
    let decl = ExtractedDecl {
        kind: head.kind,
        text,
    };
    (Some(decl), next)
}

/// Read a declaration that keeps its body: see [`super::extract_blocks`].
fn read_block(
    lines: &[&str],
    head: &Head,
    render: impl Fn(&[super::extract_blocks::Line<'_>]) -> String,
) -> (Option<ExtractedDecl>, usize) {
    let (command, next) = command_lines(lines, head.line, head.offset);
    let decl = ExtractedDecl {
        kind: head.kind,
        text: render(&command),
    };
    (Some(decl), next)
}

/// Read `alias new := old` or `alias ⟨forward, backward⟩ := old`.
///
/// The command ends with the name after `:=`. Its parts may stand on
/// following lines, also at column 0.
fn read_alias(lines: &[&str], head: &Head) -> (Option<ExtractedDecl>, usize) {
    /// An alias takes at most this many lines.
    const MAX_LINES: usize = 4;
    let mut text = String::new();
    for (taken, line) in lines.iter().enumerate().skip(head.line).take(MAX_LINES) {
        let content = if taken == head.line {
            &line[head.offset..]
        } else {
            line
        };
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(content.trim());
        let named = top_level_assign(&text).is_some_and(|at| !text[at + 2..].trim().is_empty());
        if named {
            let decl = ExtractedDecl {
                kind: head.kind,
                text,
            };
            return (Some(decl), taken + 1);
        }
    }
    (None, head.line + 1)
}

/// Read the declaration at `head`. Returns it (if it has a statement) and
/// the index of the first line after what was read.
fn read_decl(lines: &[&str], head: &Head) -> (Option<ExtractedDecl>, usize) {
    match head.kind {
        DeclKind::Alias => read_alias(lines, head),
        DeclKind::Structure => read_block(lines, head, structure_text),
        DeclKind::Inductive => read_block(lines, head, inductive_text),
        DeclKind::Class => {
            let after_keyword = &lines[head.line][head.offset + "class".len()..];
            match first_word(after_keyword).0 {
                "inductive" => read_block(lines, head, inductive_text),
                // `class abbrev C := A, B` has no fields of its own.
                "abbrev" => read_block(lines, head, joined),
                _ => read_block(lines, head, structure_text),
            }
        }
        _ => read_statement(lines, head),
    }
}

/// Every declaration of a Lean 4 source file, in order.
pub(super) fn extract_decls(content: &str) -> Vec<ExtractedDecl> {
    let text = blank_comments(content);
    let lines: Vec<&str> = text.lines().collect();
    let mut decls = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        if line.is_empty() || line.starts_with(char::is_whitespace) {
            index += 1;
            continue;
        }
        match decl_head(&lines, index) {
            Some(head) => {
                let (decl, next) = read_decl(&lines, &head);
                decls.extend(decl);
                index = next.max(index + 1);
            }
            None => index += 1,
        }
    }
    decls
}

/// The one-line text of every declaration in `content`.
pub(super) fn extract_statements(content: &str) -> Vec<String> {
    extract_decls(content).into_iter().map(|d| d.text).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(content: &str) -> Vec<String> {
        extract_decls(content).into_iter().map(|d| d.text).collect()
    }

    #[test]
    fn body_is_replaced_by_sorry() {
        assert_eq!(
            texts("theorem foo (n : Nat) : n = n := by\n  rfl\n"),
            ["theorem foo (n : Nat) : n = n := sorry"]
        );
        assert_eq!(
            texts("def f (n : Nat) : Nat :=\n  n + 1\n"),
            ["def f (n : Nat) : Nat := sorry"]
        );
    }

    #[test]
    fn continuation_lines_are_joined() {
        let src = "theorem foo (a : Nat)\n    (b : Nat) :\n    a + b = b + a := by\n  omega\n";
        assert_eq!(
            texts(src),
            ["theorem foo (a : Nat) (b : Nat) : a + b = b + a := sorry"]
        );
    }

    #[test]
    fn attributes_and_modifiers_are_skipped() {
        let src = "@[simp] theorem a : True := trivial\n\
                   @[to_additive (attr := simp) \"doc [x]\"]\nprotected lemma b : True := trivial\n\
                   private noncomputable def c : Nat := 0\n\
                   @[simp,\n  norm_cast]\ntheorem d : True := trivial\n";
        assert_eq!(
            texts(src),
            [
                "theorem a : True := sorry",
                "lemma b : True := sorry",
                "def c : Nat := sorry",
                "theorem d : True := sorry",
            ]
        );
    }

    #[test]
    fn kinds_are_recognized() {
        let src = "abbrev A := Nat\ninstance : Inhabited A := ⟨0⟩\nexample : True := trivial\n\
                   structure S where\n  x : Nat\ninductive T\n  | a\n  | b\nalias foo := bar\n";
        let kinds: Vec<DeclKind> = extract_decls(src).into_iter().map(|d| d.kind).collect();
        assert_eq!(
            kinds,
            [
                DeclKind::Abbrev,
                DeclKind::Instance,
                DeclKind::Example,
                DeclKind::Structure,
                DeclKind::Inductive,
                DeclKind::Alias,
            ]
        );
    }

    #[test]
    fn text_in_comments_is_not_a_declaration() {
        let src = "/-- The first isomorphism\ntheorem yields a homeomorphism: `X ≃ Y`\n-/\n\
                   theorem real : True := trivial\n\
                   /- nested /- theorem a : False := x -/\nlemma b : False := y -/\n\
                   -- theorem c : False := z\n";
        assert_eq!(texts(src), ["theorem real : True := sorry"]);
    }

    #[test]
    fn comments_inside_a_statement_are_dropped() {
        let src = "theorem foo (a : Nat) -- first\n    /- second -/ (b : Nat) :\n    -- third\n    a = b := sorry\n";
        assert_eq!(
            texts(src),
            ["theorem foo (a : Nat) (b : Nat) : a = b := sorry"]
        );
    }

    #[test]
    fn comment_markers_in_strings_are_kept() {
        let src = "def s : String := \"--\"\ntheorem t : s = \"/-\" := rfl\n";
        assert_eq!(
            texts(src),
            ["def s : String := sorry", "theorem t : s = \"/-\" := sorry"]
        );
    }

    #[test]
    fn let_in_the_type_does_not_end_the_statement() {
        let src = "theorem foo : let x := 1; x = 1 := rfl\n";
        assert_eq!(texts(src), ["theorem foo : let x := 1; x = 1 := sorry"]);
    }

    #[test]
    fn line_break_after_a_let_value_becomes_a_semicolon() {
        let src = "theorem foo (c : Nat) :\n    letI x := c + 1\n    letI y := x + 1\n    y = c + 2 := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["theorem foo (c : Nat) : letI x := c + 1; letI y := x + 1; y = c + 2 := sorry"]
        );
    }

    #[test]
    fn let_value_continues_on_more_indented_lines() {
        let src = "theorem foo :\n    let x := f\n      a b\n    x = 1 := rfl\n";
        assert_eq!(texts(src), ["theorem foo : let x := f a b; x = 1 := sorry"]);
    }

    #[test]
    fn let_inside_a_binder_gets_its_semicolon() {
        let src = "theorem foo (h : ∀ r : R, let U := basicOpen r\n      f U = g U) : a = b := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["theorem foo (h : ∀ r : R, let U := basicOpen r; f U = g U) : a = b := sorry"]
        );
    }

    #[test]
    fn named_arguments_do_not_end_the_statement() {
        let src = "theorem foo : bar (x := 1) = baz := rfl\n";
        assert_eq!(texts(src), ["theorem foo : bar (x := 1) = baz := sorry"]);
    }

    #[test]
    fn where_ends_the_statement() {
        let src = "def sigmaCurry : A →+ B where\n  toFun := f\n";
        assert_eq!(texts(src), ["def sigmaCurry : A →+ B := sorry"]);
        let src = "instance foo : Bar Nat\n    where\n  x := 1\n";
        assert_eq!(texts(src), ["instance foo : Bar Nat := sorry"]);
    }

    #[test]
    fn match_alternatives_end_the_statement() {
        let src = "def fact : Nat → Nat\n  | 0 => 1\n  | n + 1 => (n + 1) * fact n\n";
        assert_eq!(texts(src), ["def fact : Nat → Nat := sorry"]);
        // Several patterns share one right-hand side.
        let src = "theorem t : ∀ {n : Nat} (_ : 1 < n), n ≠ 1\n  | 0, hn\n  | 1, hn => by simp at hn\n  | n + 2, _ => by simp\n";
        assert_eq!(
            texts(src),
            ["theorem t : ∀ {n : Nat} (_ : 1 < n), n ≠ 1 := sorry"]
        );
    }

    #[test]
    fn alias_may_continue_at_column_zero() {
        let src = "@[deprecated (since := \"2026-09-08\")] alias\n_root_.A.b := A.c\n\nalias ⟨d, e⟩ :=\nf_iff\n\nalias g := h\ntheorem t : True := trivial\n";
        assert_eq!(
            texts(src),
            [
                "alias _root_.A.b := A.c",
                "alias ⟨d, e⟩ := f_iff",
                "alias g := h",
                "theorem t : True := sorry",
            ]
        );
    }

    #[test]
    fn match_alternative_on_the_statement_line() {
        let src = "lemma map_dvd (f : F) : a ∣ b → f a ∣ f b | ⟨c, h⟩ => ⟨f c, h⟩\n";
        assert_eq!(
            texts(src),
            ["lemma map_dvd (f : F) : a ∣ b → f a ∣ f b := sorry"]
        );
        // The bars of an absolute value are not alternatives.
        let src = "theorem foo (x : ℝ) : |x| ≤ 1 → P x := fun h => h\n";
        assert_eq!(texts(src), ["theorem foo (x : ℝ) : |x| ≤ 1 → P x := sorry"]);
    }

    #[test]
    fn bars_of_terms_do_not_end_the_statement() {
        // A pattern-matching lambda in the statement.
        let src = "lemma append_def : f = fun | ⟨xs, _⟩, ⟨ys, _⟩ => ⟨xs ++ ys, h⟩ := rfl\n";
        assert_eq!(
            texts(src),
            ["lemma append_def : f = fun | ⟨xs, _⟩, ⟨ys, _⟩ => ⟨xs ++ ys, h⟩ := sorry"]
        );
        let src = "lemma append_def : f = fun\n  | ⟨xs, _⟩ => xs := rfl\n";
        assert_eq!(
            texts(src),
            ["lemma append_def : f = fun | ⟨xs, _⟩ => xs := sorry"]
        );
        // The bar of a conditional expectation, inside `⟦ ⟧` or not.
        let src = "lemma c (hs : S s) : μ⟦t | m⟧ =ᵐ[μ] fun _ ↦ μ[t | s] := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["lemma c (hs : S s) : μ⟦t | m⟧ =ᵐ[μ] fun _ ↦ μ[t | s] := sorry"]
        );
        let src = "lemma d : a | b = fun x ↦ c := rfl\n";
        assert_eq!(texts(src), ["lemma d : a | b = fun x ↦ c := sorry"]);
    }

    #[test]
    fn match_in_the_statement_keeps_its_alternatives() {
        let src = "theorem fixed (F : β → Option α) : ∀ b : β,\n      match F b with\n      | none => f b = nil\n      | some a => f b = g a := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["theorem fixed (F : β → Option α) : ∀ b : β, match F b with | none => f b = nil | some a => f b = g a := sorry"]
        );
    }

    #[test]
    fn unbalanced_operator_does_not_swallow_the_next_declaration() {
        let src = "theorem comm (x : A) : x⌊d⌊d' = -(x⌊d'⌊d) := by\n  simp\n\ntheorem next : True := trivial\n";
        assert_eq!(
            texts(src),
            [
                "theorem comm (x : A) : x⌊d⌊d' = -(x⌊d'⌊d) := sorry",
                "theorem next : True := sorry",
            ]
        );
    }

    #[test]
    fn unfinished_statement_continues_at_column_zero() {
        let src = "theorem l_csSup (hne : s.Nonempty) :\nl (sSup s) = ⨆ x : s, l x :=\nEq.symm foo\n\ntheorem next : True := trivial\n";
        assert_eq!(
            texts(src),
            [
                "theorem l_csSup (hne : s.Nonempty) : l (sSup s) = ⨆ x : s, l x := sorry",
                "theorem next : True := sorry",
            ]
        );
    }

    #[test]
    fn absolute_value_line_is_not_a_match_alternative() {
        let src = "theorem foo (x : ℝ) :\n    |x| ≤ 1 := fun h => h\n";
        assert_eq!(texts(src), ["theorem foo (x : ℝ) : |x| ≤ 1 := sorry"]);
    }

    #[test]
    fn declaration_without_body_keeps_its_type() {
        assert_eq!(
            texts("axiom a : Nat\n\ntheorem b : True := trivial\n").len(),
            2
        );
        assert_eq!(texts("axiom a : Nat\n")[0], "axiom a : Nat");
    }

    #[test]
    fn statements_of_every_kind_are_extracted() {
        let src = "theorem a : True := trivial\ninstance : Inhabited Nat := ⟨0⟩\nabbrev N := Nat\n";
        assert_eq!(
            extract_statements(src),
            [
                "theorem a : True := sorry",
                "instance : Inhabited Nat := sorry",
                "abbrev N := sorry"
            ]
        );
    }

    #[test]
    fn next_command_ends_a_declaration_without_body() {
        let src = "opaque f : Nat → Nat\nvariable (n : Nat)\ntheorem g : True := trivial\n";
        assert_eq!(
            texts(src),
            ["opaque f : Nat → Nat", "theorem g : True := sorry"]
        );
    }
}
