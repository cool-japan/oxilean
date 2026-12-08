//! Extraction of declaration statements from Lean 4 source text.
//!
//! The harness measures *statements*. For every declaration command of a
//! Lean 4 file it takes the keyword, the name, the binders and the type, and
//! puts `sorry` in place of the body:
//!
//! - comments are ignored, so text inside a comment is never a declaration
//!   and a comment inside a declaration is not part of the statement;
//! - attributes (`@[simp]`) and modifiers (`private`, `protected`,
//!   `noncomputable`, …) in front of the keyword are skipped, and so is a
//!   command in front of it on the same line (`variable (p) in lemma …`);
//! - a declaration starts at column 0, or at the column of the declarations
//!   of a `mutual … end` block; it ends before the next line that is not
//!   indented beyond that column and cannot continue it;
//! - the statement ends at the declaration's own `:=` (not at the `:=` of a
//!   `let` or `have` inside the type), at `where`, or at the first
//!   pattern-matching alternative;
//! - a line break that ends the value of a `let` or `have` inside the type is
//!   kept as `;`, because joining the lines with a space would merge the
//!   value and the body;
//! - a tactic block that is such a value gets parentheses, and the line
//!   breaks between its tactics become `;`: `have h : T := (by tac; tac); P`.
//!   Only the indentation says where the block ends;
//! - the items of a `do` block and the steps of a `calc` chain are separated
//!   by `;`, Lean's own separator, where a line starts at their column
//!   (Lean's column rule): `do let x ← f; g x`, `calc a = b := p; _ = c := q`.
//!   The items of `do` start at the column of the first item. The steps of
//!   `calc` start at the column of the first step when it stands on the line
//!   after the keyword; when the first step stands on the keyword's line,
//!   the second step is the first later line that starts with `_` (the lines
//!   before it, such as a tactic proof, continue the first step) and sets
//!   the column. A `do` or `calc` that is the value of a `let` /
//!   `have` gets parentheses, as a tactic block does, so that the `;` before
//!   the body is not read as one more item: `have h := (do a; b); P`.
//!   A `do` or `calc` that ends inside an item of an enclosing block, when
//!   the next item of that block starts (`let y ← do …` followed by the next
//!   item), gets parentheses for the same reason. A line that starts with
//!   `else`, `then`, a `|` or an infix operator continues the item or step
//!   (an `else` aligned with its `if`, alternatives aligned with their
//!   `match`, `calc a` followed by `= b := p` on the next line).
//!
//! A `structure`, `class` or `inductive` keeps its fields or constructors,
//! and an `alias` is kept whole; see [`super::extract_blocks`].

use super::extract_blocks::{command_lines, inductive_text, joined, structure_text};
use super::scan::{first_word, is_closer, is_opener, top_level_assign, top_level_word};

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

/// Commands that may stand in front of a declaration: `open Foo in theorem …`.
const PREFIX_COMMANDS: [&str; 7] = [
    "variable",
    "open",
    "set_option",
    "omit",
    "include",
    "universe",
    "attribute",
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
    /// 1-based line on which the command starts: the line of its first
    /// attribute, modifier or prefix command (`open … in`), else of its
    /// keyword. A doc comment in front of it is not counted.
    pub(super) line: usize,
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
    /// Index of the line the command starts on (attributes, modifiers and
    /// prefix commands included).
    start: usize,
    /// Index of the line the keyword is on.
    line: usize,
    /// Byte offset of the keyword in that line.
    offset: usize,
    /// Column at which the command starts (its attributes included). A line
    /// that is not indented beyond it belongs to the next command, unless it
    /// can only continue this one.
    base: usize,
}

/// Number of white-space characters `line` starts with.
pub(super) fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).count()
}

/// Recognize a declaration command that starts on line `start`.
///
/// Attributes, modifiers and a command in front of the declaration
/// (`variable (p) in`) are skipped; each of them may stand on its own line,
/// and an attribute list may span several lines.
fn decl_head(lines: &[&str], start: usize) -> Option<Head> {
    let base = indent_of(lines.get(start)?);
    let mut line = start;
    let mut offset = 0usize;
    loop {
        let text = lines.get(line)?;
        let rest = &text[offset..];
        offset += rest.len() - rest.trim_start().len();
        let rest = &text[offset..];
        if rest.is_empty() {
            // What was skipped had a line of its own: the keyword follows on
            // the next line.
            line += 1;
            offset = 0;
            if lines.get(line)?.trim().is_empty() {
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
        if PREFIX_COMMANDS.contains(&word) {
            offset += top_level_word(rest, "in")? + "in".len();
            continue;
        }
        let kind = DeclKind::from_keyword(word)?;
        let after = &rest[word_len..];
        if after.is_empty() || after.starts_with(char::is_whitespace) {
            return Some(Head {
                kind,
                start,
                line,
                offset,
                base,
            });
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
    /// The value ends with a tactic block (`:= by …`). The block runs to the
    /// end of the value, and nothing in it is part of the statement.
    tactic: bool,
}

/// What the line break before a line means for the `let` / `have` whose
/// value is being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineBreak {
    /// The value ends here: the line starts the body.
    Body,
    /// The value ends here, and it ends with a tactic block whose `by`
    /// stands at this byte offset of the text.
    BodyAfterTactics(usize),
    /// The value ends here, and it is a `do` block or a `calc` chain whose
    /// keyword stands at this byte offset of the text.
    BodyAfterBlock(usize),
    /// The line starts the next tactic of the block that is the value.
    NextTactic,
}

/// Write into `text`, the one-line form read so far, what a line break
/// stood for.
pub(super) fn mark_line_break(text: &mut String, line_break: Option<LineBreak>) {
    match line_break {
        Some(LineBreak::Body) => text.push(';'),
        Some(LineBreak::BodyAfterTactics(by)) | Some(LineBreak::BodyAfterBlock(by)) => {
            // `(by tac; tac);` — the parentheses keep the end of the block.
            if text.is_char_boundary(by) {
                text.insert(by, '(');
                text.push(')');
            }
            text.push(';');
        }
        Some(LineBreak::NextTactic) if !text.trim_end().ends_with(';') => text.push(';'),
        Some(LineBreak::NextTactic) | None => {}
    }
}

/// A `do` block or `calc` chain met in a statement.
#[derive(Clone, Copy, Debug)]
struct LayoutBlock {
    /// Bracket depth of its items (inside the braces of `do { … }`).
    depth: usize,
    /// Column of its items (steps), once known.
    column: Option<usize>,
    /// A `calc` whose first step stands on the line of the keyword: the
    /// next line at a new column starts the second step.
    step_on_keyword_line: bool,
    /// Byte offset of the keyword in the text, when the block is the value
    /// of a `let` / `have`.
    value_at: Option<usize>,
    /// Byte offset of the keyword in the text, when the block stands inside
    /// an item of an enclosing block (and is no `let` / `have` value).
    nested_at: Option<usize>,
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
    /// Byte offset, in the text the caller builds, of the `by` that opened
    /// the tactic block being read.
    tactic_mark: Option<usize>,
    /// Column of the tactics of that block, once its first tactic was seen.
    tactic_column: Option<usize>,
    /// `do` blocks and `calc` chains being read, innermost last.
    blocks: Vec<LayoutBlock>,
    /// Offset of the keyword of a block that was the value of a binding and
    /// ended at the line break being read (see [`Self::block_break`]).
    block_mark: Option<usize>,
    /// Offset of the keyword of a block nested in an item of an enclosing
    /// block, which ended where the next item of that block starts.
    item_mark: Option<usize>,
}

impl StatementScanner {
    /// Bracket depth after the lines read so far.
    pub(super) fn depth(&self) -> usize {
        self.depth
    }

    /// Whether a tactic block that is the value of a `let` / `have` is being
    /// read.
    pub(super) fn in_tactic_block(&self) -> bool {
        self.open.last().is_some_and(|b| b.tactic)
    }

    /// Scan one line that starts at column `indent`. Returns the index in
    /// `chars` where the statement ends — at its own `:=`, at `where` or at
    /// a pattern-matching alternative — if it ends on this line.
    pub(super) fn feed(&mut self, indent: usize, chars: &[char]) -> Option<usize> {
        self.feed_at(0, indent, chars)
    }

    /// [`Self::feed`] for a caller that builds the one-line text: `base` is
    /// the byte offset this line gets in that text, so that
    /// [`Self::line_break`] can say where a tactic block started.
    pub(super) fn feed_at(&mut self, base: usize, indent: usize, chars: &[char]) -> Option<usize> {
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if let Some(end) = literal_end(chars, i) {
                i = end;
                continue;
            }
            match c {
                _ if is_opener(c) => self.depth += 1,
                _ if is_closer(c) => {
                    self.depth = self.depth.saturating_sub(1);
                    let depth = self.depth;
                    self.pending.retain(|b| b.depth <= depth);
                    self.open.retain(|b| b.depth <= depth);
                    self.blocks.retain(|b| b.depth <= depth);
                    if !self.in_tactic_block() {
                        self.tactic_mark = None;
                        self.tactic_column = None;
                    }
                }
                // A tactic block is not part of the statement: its `:=`,
                // `;` and `|` are its own. It ends with the bracket around
                // it or at a line break, see `line_break`.
                _ if self.in_tactic_block() && is_word_start(c) => {
                    i = word_end(chars, i);
                    continue;
                }
                // Any other character of a tactic block is passed over: the
                // arms below read the statement, not the block.
                _ if self.in_tactic_block() => {}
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
                // `let x ← e` in a `do` block binds without `:=`.
                '\u{2190}' => self.drop_pending_let(),
                '<' if chars.get(i + 1) == Some(&'-') => self.drop_pending_let(),
                ':' if self.depth == 0 => self.has_type = true,
                '|' if self.depth == 0 && self.has_type && !self.term_alternatives => {
                    let before: String = chars[..i].iter().collect();
                    if expects_alternatives(&before) {
                        self.term_alternatives = true;
                    } else if starts_alternative(chars, i) {
                        return Some(i);
                    }
                }
                ';' if self.open.last().is_some_and(|b| b.depth == self.depth) => {
                    self.open.pop();
                }
                ';' => {}
                _ if is_word_start(c) => {
                    let end = word_end(chars, i);
                    let word: String = chars[i..end].iter().collect();
                    let ends_word = chars.get(end).is_none_or(|n| n.is_whitespace());
                    match word.as_str() {
                        "let" | "letI" | "have" | "haveI" if ends_word => {
                            self.pending.push(Binding {
                                depth: self.depth,
                                column: indent + i,
                                tactic: false,
                            });
                        }
                        "by" if ends_word => {
                            let depth = self.depth;
                            if let Some(binding) = self.open.last_mut().filter(|b| b.depth == depth)
                            {
                                binding.tactic = true;
                                let before: usize = chars[..i].iter().map(|c| c.len_utf8()).sum();
                                self.tactic_mark = Some(base + before);
                                self.tactic_column = chars[end..]
                                    .iter()
                                    .position(|c| !c.is_whitespace())
                                    .map(|k| indent + end + k);
                            }
                        }
                        "where" if self.depth == 0 => return Some(i),
                        "do" | "calc" if ends_word => {
                            let before: usize = chars[..i].iter().map(|c| c.len_utf8()).sum();
                            self.open_block(&word, base + before, indent, chars, end);
                        }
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

    /// The `let` of a `do` item `let x ← e` is no binding waiting for `:=`.
    fn drop_pending_let(&mut self) {
        let depth = self.depth;
        if let Some(at) = self.pending.iter().rposition(|b| b.depth == depth) {
            self.pending.remove(at);
        }
    }

    /// Start a `do` block or `calc` chain whose keyword `word` ends at
    /// `chars[end]` and stands at byte `offset` of the text.
    fn open_block(&mut self, word: &str, offset: usize, indent: usize, chars: &[char], end: usize) {
        let mut first = chars[end..]
            .iter()
            .position(|c| !c.is_whitespace())
            .map(|k| end + k);
        let mut depth = self.depth;
        if word == "do" && first.is_some_and(|k| chars[k] == '{') {
            depth += 1;
            first = first.and_then(|k| {
                chars[k + 1..]
                    .iter()
                    .position(|c| !c.is_whitespace())
                    .map(|m| k + 1 + m)
            });
        }
        let is_value = self
            .open
            .last()
            .is_some_and(|b| b.depth == self.depth && !b.tactic)
            && chars[..chars.len().min(end.saturating_sub(word.chars().count()))]
                .iter()
                .collect::<String>()
                .trim_end()
                .ends_with(":=");
        let nested = !is_value && self.blocks.last().is_some_and(|b| b.depth == self.depth);
        let (column, step_on_keyword_line) = if word == "calc" {
            (None, first.is_some())
        } else {
            (first.map(|k| indent + k), false)
        };
        self.blocks.push(LayoutBlock {
            depth,
            column,
            step_on_keyword_line,
            value_at: is_value.then_some(offset),
            nested_at: nested.then_some(offset),
        });
    }

    /// Whether the line break before a line at column `indent` separates two
    /// items of the innermost `do` block or two steps of the innermost
    /// `calc` chain (Lean's column rule). A line left of the items ends the
    /// block. `complete` says whether the text read so far ends with a
    /// complete term, and `line` is the line (trimmed). A line that starts
    /// with a token continuing the current item (see [`continues_block_item`])
    /// never starts an item. The steps of a `calc` whose first step stands on
    /// the keyword's line start at the first later line that starts with `_`
    /// (lines before it continue the first step, such as its tactic proof).
    /// Call before [`Self::line_break`]; when it returns true,
    /// [`Self::take_item_mark`] says whether a nested block needs brackets.
    pub(super) fn block_break(&mut self, indent: usize, complete: bool, line: &str) -> bool {
        let continues = continues_block_item(line);
        let starts_step =
            line.starts_with('_') && line[1..].chars().next().is_none_or(char::is_whitespace);
        self.item_mark = None;
        let mut nested_end = None;
        while let Some(block) = self.blocks.last_mut() {
            if block.depth != self.depth {
                return false;
            }
            match block.column {
                None => {
                    if continues || (block.step_on_keyword_line && !starts_step) {
                        return false;
                    }
                    block.column = Some(indent);
                    return block.step_on_keyword_line && complete;
                }
                Some(column) if indent < column => {
                    if let Some(at) = block.value_at {
                        self.block_mark = Some(at);
                    }
                    // Innermost first: the outermost nested block that ends
                    // here is the one to bracket.
                    if let Some(at) = block.nested_at {
                        nested_end = Some(at);
                    }
                    self.blocks.pop();
                }
                Some(column) => {
                    if indent == column && complete && !continues {
                        self.drop_pending_let();
                        self.item_mark = nested_end;
                        return true;
                    }
                    return false;
                }
            }
        }
        false
    }

    /// The offset of the keyword of a nested block that ended at the item
    /// break [`Self::block_break`] just reported, if any.
    pub(super) fn take_item_mark(&mut self) -> Option<usize> {
        self.item_mark.take()
    }

    /// What the line break before a line at column `indent` means for the
    /// innermost `let` / `have` whose value is being read. `complete` says
    /// whether the text read so far ends with a complete term.
    ///
    /// Lean ends the value of `let x := v` at a line break when the next
    /// line is not indented beyond the `let` keyword, unless an operator at
    /// the end of the line still waits for its operand. A tactic block ends
    /// there whatever its last tactic looks like, and a line at the column
    /// of its tactics starts the next one.
    pub(super) fn line_break(&mut self, indent: usize, complete: bool) -> Option<LineBreak> {
        let block_mark = self.block_mark.take();
        let binding = *self.open.last()?;
        if binding.depth != self.depth {
            return None;
        }
        if !binding.tactic {
            // A `do` / `calc` value that ended at this line break (the line
            // is left of its items) ends the value too.
            if complete && (indent <= binding.column || block_mark.is_some()) {
                self.open.pop();
                return Some(block_mark.map_or(LineBreak::Body, LineBreak::BodyAfterBlock));
            }
            return None;
        }
        if indent <= binding.column {
            self.open.pop();
            self.tactic_column = None;
            return self.tactic_mark.take().map(LineBreak::BodyAfterTactics);
        }
        match self.tactic_column {
            None => {
                self.tactic_column = Some(indent);
                None
            }
            Some(column) if column == indent => Some(LineBreak::NextTactic),
            Some(_) => None,
        }
    }
}

/// Follows a term over the lines it spans: whether a bracket is open, and
/// whether a tactic block has started outside all brackets. Such a block
/// runs to the end of the term.
#[derive(Default)]
pub(super) struct TermTail {
    depth: usize,
    tactic: bool,
}

impl TermTail {
    /// Read the next piece of the term.
    pub(super) fn feed(&mut self, chars: &[char]) {
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if let Some(end) = literal_end(chars, i) {
                i = end;
                continue;
            }
            if is_opener(c) {
                self.depth += 1;
            } else if is_closer(c) {
                self.depth = self.depth.saturating_sub(1);
            } else if is_word_start(c) {
                let end = word_end(chars, i);
                if self.depth == 0 && chars[i..end] == ['b', 'y'] {
                    self.tactic = true;
                }
                i = end;
                continue;
            }
            i += 1;
        }
    }

    /// Whether a bracket of the term is still open.
    pub(super) fn is_open(&self) -> bool {
        self.depth > 0
    }

    /// Whether the term ends with a tactic block.
    pub(super) fn in_tactic_block(&self) -> bool {
        self.tactic
    }
}

/// Index after the string, the character literal or the «quoted identifier»
/// that starts at `i`, if one starts there.
fn literal_end(chars: &[char], i: usize) -> Option<usize> {
    match chars[i] {
        '"' => Some(skip_string(chars, i)),
        '\'' if is_char_literal(chars, i) => {
            let length = if chars.get(i + 1) == Some(&'\\') {
                4
            } else {
                3
            };
            Some((i + length).min(chars.len()))
        }
        '\u{AB}' => {
            let close = chars[i..].iter().position(|&c| c == '\u{BB}');
            Some(close.map_or(chars.len(), |k| i + k + 1))
        }
        _ => None,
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
///
/// The test asks what the last character waits for, not what it completes:
/// a symbol the harness does not know (`f♯`, `⸨x⸩`) ends a term.
pub(super) fn ends_with_complete_term(text: &str) -> bool {
    let text = text.trim_end();
    match text.chars().next_back() {
        // `Type*` and `Sort*`; every hypothesis in the location of a tactic
        // (`simp at *`). Elsewhere `*` waits for its right operand.
        Some('*') => {
            let before = &text[..text.len() - 1];
            before.ends_with("Type") || before.ends_with("Sort") || before.ends_with(" at ")
        }
        // `|x|` ends with a bar; so do the operators `<|` and `||`.
        Some('|') => !(text.ends_with("<|") || text.ends_with("||")),
        // `ℕ+`, the positive natural numbers. Elsewhere `+` waits for its
        // right operand.
        Some('+') => text.ends_with("\u{2115}+"),
        Some(c) => !waits_for_more(c),
        None => false,
    }
}

/// Whether a term cannot end with `c`: an operator that waits for its
/// operand, a separator or an opening bracket.
fn waits_for_more(c: char) -> bool {
    // Closing brackets and quotes, `|x|` and `‖x‖`.
    const CLOSERS: &str = ")]}\"'|\u{27E9}\u{2984}\u{BB}\u{2016}\u{27EB}\u{230B}\u{2309}\u{27E7}\u{203A}\u{2046}\u{27EF}\u{298C}\u{231D}\u{231F}\u{27ED}\u{2986}\u{2988}";
    // Postfix operators inside the ranges of operators below: `x∗`, `x⋆`.
    const POSTFIX: &str = "\u{2217}\u{22C6}";
    // Terms that are one symbol: `∅`, `∞`, `⊤`, `⊥`, `⋯`; and `⊢`, the goal
    // in the location of a tactic (`simp at h ⊢`).
    const ATOMS: &str = "\u{2205}\u{221E}\u{22A4}\u{22A5}\u{22EF}\u{22A2}";
    // Operators and opening brackets outside those ranges: `×`, `÷`, `¬`,
    // `•`, `‹`, `«`, `⁅`, `⸨`.
    const WAITING: &str = "\u{D7}\u{F7}\u{AC}\u{2022}\u{2039}\u{AB}\u{2045}\u{2E28}";
    if c.is_alphanumeric() || CLOSERS.contains(c) || POSTFIX.contains(c) || ATOMS.contains(c) {
        return false;
    }
    if c.is_ascii() {
        // `_`, `!` and `?` end an identifier or a term; every other ASCII
        // sign is an operator, a separator or an opening bracket.
        return !matches!(c, '_' | '!' | '?');
    }
    is_opener(c)
        || WAITING.contains(c)
        || matches!(
            u32::from(c),
            // Arrows, mathematical operators, miscellaneous technical signs
            0x2190..=0x23FF
            // Geometric shapes: `▸`, `◁`, `▷`
            | 0x25A0..=0x25FF
            // Miscellaneous mathematical symbols A, supplemental arrows A
            | 0x27C0..=0x27FF
            // Supplemental arrows B, miscellaneous mathematical symbols B,
            // supplemental mathematical operators, miscellaneous symbols
            // and arrows: `⧸`, `⨯`, `⨿`, `⬝`
            | 0x2900..=0x2BFF
        )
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

/// Whether a line that is not indented beyond the command can only continue
/// the statement above it. No command starts with a bar, a bracket or a
/// colon: these are alternatives, binders and the type.
/// Whether a line that starts with `trimmed` continues the current item of a
/// `do` block or step of a `calc` chain even at their column: `else` / `then`
/// of an `if`, the `|` of an alternative, or an infix operator (`= b := p`
/// after `calc a`, `<|> g`).
fn continues_block_item(trimmed: &str) -> bool {
    const WORDS: &[&str] = &["else", "then"];
    const OPERATORS: &[&str] = &[
        "|", "=", "≠", "<", ">", "≤", "≥", "↔", "∧", "∨", "+", "*", "/", "^", "∣", "⊆", "⊂", "⊇",
        "⊃", "∈", "∉", "≡", "≃", "≅", "≈", "→", "∘", "•", "∪", "∩", "×", "⊔", "⊓", "≪", "≫", "⋯",
        "%",
    ];
    let word_end = trimmed
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(trimmed.len());
    WORDS.contains(&&trimmed[..word_end]) || OPERATORS.iter().any(|op| trimmed.starts_with(op))
}

/// Put brackets around the nested block whose keyword stands at byte `at`
/// of `text` (see [`StatementScanner::take_item_mark`]): it ends here, before
/// the `;` that separates the items of the enclosing block.
fn close_nested_block(text: &mut String, at: Option<usize>) {
    let Some(at) = at else {
        return;
    };
    if !text.is_char_boundary(at) {
        return;
    }
    let end = text.trim_end().len();
    let close = if text[..end].ends_with(';') {
        end - 1
    } else {
        end
    };
    text.insert(close, ')');
    text.insert(at, '(');
}

fn continues_the_statement(trimmed: &str) -> bool {
    trimmed.starts_with(['|', '(', '[', '{', '\u{2983}', '\u{27E8}', ':'])
        || super::scan::starts_with_word(trimmed, "where")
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
            && !line.trim().is_empty()
            && indent_of(line) <= head.base
            && !continues_the_statement(line.trim_start())
            && ends_with_complete_term(&text)
        {
            // The next command. (A line at the column of the command still
            // belongs to the statement while an operator, a comma or the `:`
            // of the type waits for what follows it.)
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
        let in_term = scanner.depth == 0 && scanner.has_type && !scanner.in_tactic_block();
        if !first && in_term && trimmed.starts_with('|') {
            if expects_alternatives(&text) {
                scanner.term_alternatives = true;
            } else if !scanner.term_alternatives && is_match_alternative(lines, index) {
                ended = true;
                break;
            }
        }
        if !first {
            let complete = ends_with_complete_term(&text);
            let next_item = scanner.block_break(indent, complete, trimmed);
            let line_break = scanner.line_break(indent, complete);
            mark_line_break(&mut text, line_break);
            if next_item {
                close_nested_block(&mut text, scanner.take_item_mark());
                if !text.trim_end().ends_with(';') {
                    text.push(';');
                }
            }
        }
        let chars: Vec<char> = trimmed.chars().collect();
        if !text.is_empty() {
            text.push(' ');
        }
        match scanner.feed_at(text.len(), indent, &chars) {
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
    } else {
        // No body: an `axiom`, or an `opaque` constant without a value. A
        // head with neither a body nor a type is kept as it was read, so
        // that it shows up as a failure instead of disappearing.
        statement.to_string()
    };
    let decl = ExtractedDecl {
        kind: head.kind,
        line: head.start + 1,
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
    let (command, next) = command_lines(lines, head.line, head.offset, head.base);
    let decl = ExtractedDecl {
        kind: head.kind,
        line: head.start + 1,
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
                line: head.start + 1,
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
    // Inside `mutual … end` the declarations may be indented: `Some` holds
    // their column once the first one was seen.
    let mut mutual: Option<Option<usize>> = None;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            index += 1;
            continue;
        }
        let indent = indent_of(line);
        if indent == 0 {
            if trimmed == "mutual" {
                mutual = Some(None);
                index += 1;
                continue;
            }
            if first_word(trimmed).0 == "end" {
                mutual = None;
            }
        } else if mutual.is_none_or(|column| column.is_some_and(|c| c != indent)) {
            index += 1;
            continue;
        }
        match decl_head(&lines, index) {
            Some(head) => {
                if let Some(column) = mutual.as_mut() {
                    column.get_or_insert(head.base);
                }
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
    fn value_that_ends_with_a_symbol_is_complete() {
        let src = "theorem t (h : s₁ = s₂) :\n    letI : Nonempty s₂ := h ▸ ‹_›\n    letI : B := ⊤\n    P := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["theorem t (h : s₁ = s₂) : letI : Nonempty s₂ := h ▸ ‹_›; letI : B := ⊤; P := sorry"]
        );
    }

    #[test]
    fn complete_terms_and_waiting_operators() {
        for complete in [
            "α → ℝ≥0∞",
            "Type*",
            "Sort*",
            "x ≤ ⊤",
            "a = ∅",
            "simp at *",
            "simp at h ⊢",
            "‹_›",
            "⁅x, y⁆",
            "x⋆",
            "K⟮y⟯",
            "f♯",
            "⸨x⸩",
            "n‼",
            "a′",
            "M✶",
            "xᶜ",
            "x⁻¹",
            "Gᵐᵒᵖ",
            "x.1",
            "|x|",
            "‖x‖",
            "⌊x⌋₊",
            "f x'",
            "n !",
            "\"s\"",
            "X _⦋0⦌",
            "(· + ·)",
            "n : ℕ+",
        ] {
            assert!(ends_with_complete_term(complete), "{complete}");
        }
        for waiting in [
            "a *",
            "a →",
            "a = b ∧",
            "f (",
            "x,",
            "a ≤",
            "h :",
            "x :=",
            "f ≫",
            "X ⟶",
            "h ▸",
            "c •",
            "a ∣",
            "f ∘",
            "s ×",
            "fun x ↦",
            "fun x =>",
            "A ⧸",
            "x ∈",
            "¬",
            "a ⬝",
            "F ⥤",
            "f <|",
            "⟨",
            "‹",
            "[",
            "a ⊗",
            "x ∉",
            "",
            "  ",
            "a ||",
            "a |||",
            "a +",
            "ℕ +",
        ] {
            assert!(!ends_with_complete_term(waiting), "{waiting}");
        }
    }

    #[test]
    fn tactic_block_as_a_value_gets_parentheses() {
        let src = "def isC (f : X ⟶ Y) :\n    have r₁ : h ≫ x = f := by\n      rw [← assoc]; apply congrArg (· ≫ inl s) hhx\n    have r₂ : h ≫ y = g := by\n      obtain ⟨a, b⟩ := foo\n      simp at h ⊢\n    IsColimit (mk r₁ r₂) :=\n  foo\n";
        assert_eq!(
            texts(src),
            ["def isC (f : X ⟶ Y) : have r₁ : h ≫ x = f := (by rw [← assoc]; apply congrArg (· ≫ inl s) hhx); have r₂ : h ≫ y = g := (by obtain ⟨a, b⟩ := foo; simp at h ⊢); IsColimit (mk r₁ r₂) := sorry"]
        );
    }

    #[test]
    fn tactic_block_on_the_line_of_its_binding() {
        let src = "lemma l (X₂ : C₂) :\n    letI : W₁.IsMultiplicative := by rw [hW₁]; infer_instance\n    IsConnected (Φ.RightResolution X₂) := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["lemma l (X₂ : C₂) : letI : W₁.IsMultiplicative := (by rw [hW₁]; infer_instance); IsConnected (Φ.RightResolution X₂) := sorry"]
        );
    }

    #[test]
    fn tactic_block_after_a_lambda_gets_parentheses() {
        let src =
            "def d :\n    let f : ℕ → ℕ := fun n => by\n      exact n\n    f 0 = 0 := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["def d : let f : ℕ → ℕ := fun n => (by exact n); f 0 = 0 := sorry"]
        );
    }

    #[test]
    fn tactic_block_inside_brackets_ends_at_the_line_break() {
        let src = "theorem b : P (have h : T := by simp\n      h) ∧ Q := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["theorem b : P (have h : T := (by simp); h) ∧ Q := sorry"]
        );
    }

    #[test]
    fn assignment_in_a_tactic_block_does_not_end_the_statement() {
        let src = "theorem c :\n    have h : T := by\n      obtain ⟨a, b⟩ := foo\n      cases a with\n      | inl x => exact x\n      | inr y => exact y\n    P h := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["theorem c : have h : T := (by obtain ⟨a, b⟩ := foo; cases a with; | inl x => exact x; | inr y => exact y); P h := sorry"]
        );
    }

    #[test]
    fn do_items_at_their_column_are_separated() {
        let src = "theorem mmap_cons (a) : mmap f (a ::ᵥ v) = do\n    let h' ← f a\n    let t' ← mmap f v\n    pure (h' ::ᵥ t') := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["theorem mmap_cons (a) : mmap f (a ::ᵥ v) = do let h' ← f a; let t' ← mmap f v; pure (h' ::ᵥ t') := sorry"]
        );
    }

    #[test]
    fn do_items_on_the_keyword_line_set_the_column() {
        let src = "theorem e : f = fun v => do { let n ← g v\n                              let ns ← h v\n                              pure (n :: ns) } := rfl\n";
        assert_eq!(
            texts(src),
            ["theorem e : f = fun v => do { let n ← g v; let ns ← h v; pure (n :: ns) } := sorry"]
        );
    }

    #[test]
    fn continuation_lines_of_a_do_item_are_joined() {
        let src = "theorem e : f = do\n    let x ← g\n      a b\n    pure x := rfl\n";
        assert_eq!(
            texts(src),
            ["theorem e : f = do let x ← g a b; pure x := sorry"]
        );
    }

    #[test]
    fn calc_steps_after_the_first_line_are_separated() {
        let src = "theorem m (f : Fin (m * n) → α) : g = f ⟨i * n + j,\n    calc ↑i * n + j < (i + 1) * n := h.trans_eq (by rw [Nat.add_mul])\n      _ ≤ _ := Nat.mul_le_mul_right _ i.prop⟩ := by\n  simp\n";
        assert_eq!(
            texts(src),
            ["theorem m (f : Fin (m * n) → α) : g = f ⟨i * n + j, calc ↑i * n + j < (i + 1) * n := h.trans_eq (by rw [Nat.add_mul]); _ ≤ _ := Nat.mul_le_mul_right _ i.prop⟩ := sorry"]
        );
    }

    #[test]
    fn calc_with_its_first_step_on_the_next_line() {
        let src = "theorem m : P (calc\n      a = b := p\n      _ = c := q) := rfl\n";
        assert_eq!(
            texts(src),
            ["theorem m : P (calc a = b := p; _ = c := q) := sorry"]
        );
    }

    #[test]
    fn do_as_a_let_value_gets_parentheses() {
        let src = "def d :\n    let x := do\n      let y ← g\n      pure y\n    P x := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["def d : let x := (do let y ← g; pure y); P x := sorry"]
        );
    }

    #[test]
    fn a_bind_in_a_do_item_does_not_wait_for_assign() {
        let src = "theorem t : f = (do let x ← g\n                    pure x) := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["theorem t : f = (do let x ← g; pure x) := sorry"]
        );
    }

    #[test]
    fn a_do_nested_in_an_item_is_bracketed_before_the_next_item() {
        let src = "theorem t : g = do\n      let x ← f a\n      let y ← do\n        let z ← f b\n        pure z\n      pure (x, y) := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["theorem t : g = do let x ← f a; let y ← (do let z ← f b; pure z); pure (x, y) := sorry"]
        );
    }

    #[test]
    fn else_aligned_with_its_if_continues_the_do_item() {
        let src = "theorem t : g = do\n      if c then\n        f a\n      else\n        f b\n      pure x := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["theorem t : g = do if c then f a else f b; pure x := sorry"]
        );
    }

    #[test]
    fn alternatives_aligned_with_their_match_continue_the_do_item() {
        let src = "theorem t : g = do\n      match x with\n      | 0 => f a\n      | _ => f b\n      pure x := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["theorem t : g = do match x with | 0 => f a | _ => f b; pure x := sorry"]
        );
    }

    #[test]
    fn a_multi_line_proof_of_the_first_calc_step_does_not_set_the_step_column() {
        let src = "theorem t : P (calc a = b := by\n          simp\n          ring\n      _ = c := q) := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["theorem t : P (calc a = b := by simp ring; _ = c := q) := sorry"]
        );
    }

    #[test]
    fn a_do_value_that_ends_left_of_its_items_ends_the_let_value() {
        let src = "theorem t :\n    P (let r := do\n          let x ← f a\n          pure x\n        r) := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["theorem t : P (let r := (do let x ← f a; pure x); r) := sorry"]
        );
    }

    #[test]
    fn a_calc_relation_on_the_line_after_the_first_term_continues_the_step() {
        let src = "theorem t : P (calc a\n        = b := p\n      _ = c := q) := by\n  rfl\n";
        assert_eq!(
            texts(src),
            ["theorem t : P (calc a = b := p; _ = c := q) := sorry"]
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
    fn binders_may_continue_at_column_zero() {
        let src = "theorem l (a : Nat) (b : Nat)\n(c : Nat) : a = a := rfl\n\ntheorem m [A s]\n[Finite s] : P := by\n  simp\n";
        assert_eq!(
            texts(src),
            [
                "theorem l (a : Nat) (b : Nat) (c : Nat) : a = a := sorry",
                "theorem m [A s] [Finite s] : P := sorry"
            ]
        );
    }

    #[test]
    fn head_without_a_statement_is_not_dropped() {
        assert_eq!(
            texts("theorem lost (a : Nat)\n\ndef next : Nat := 1\n"),
            ["theorem lost (a : Nat)", "def next : Nat := sorry"]
        );
    }

    #[test]
    fn keyword_may_be_indented_after_its_attributes() {
        let src = "@[deprecated (since := \"2026-09-28\")]\n  alias a := b\n\n@[simp]\n  lemma c : True := trivial\n";
        assert_eq!(texts(src), ["alias a := b", "lemma c : True := sorry"]);
    }

    #[test]
    fn declarations_of_a_mutual_block_may_be_indented() {
        let src = "mutual\n  @[instance_reducible]\n  def even : Nat → Bool\n    | 0 => true\n    | n + 1 => odd n\n\n  inductive T : Type\n    | a : T\n    | b : U → T\n\n  theorem t : even 0 = true := by\n    simp\n    def not_a_declaration := 1\nend\n\n  def indented_outside : Nat := 1\ntheorem after : True := trivial\n";
        assert_eq!(
            texts(src),
            [
                "def even : Nat → Bool := sorry",
                "inductive T : Type | a : T | b : U → T",
                "theorem t : even 0 = true := sorry",
                "theorem after : True := sorry"
            ]
        );
    }

    #[test]
    fn command_in_front_of_a_declaration_is_skipped() {
        let src = "variable (p) in protected lemma zero_le : 0 ≤ p := add_zero p\n\nopen Classical in\ntheorem c : P ∨ ¬P := em P\n\nset_option maxHeartbeats 400000 in\n@[simp]\ntheorem d : True := trivial\n\nopen Nat\n\ntheorem e : True := trivial\n";
        assert_eq!(
            texts(src),
            [
                "lemma zero_le : 0 ≤ p := sorry",
                "theorem c : P ∨ ¬P := sorry",
                "theorem d : True := sorry",
                "theorem e : True := sorry"
            ]
        );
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
