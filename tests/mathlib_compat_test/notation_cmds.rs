//! The commands of a Lean 4 source file, as far as notation needs them.
//!
//! A Lean 4 parser that reads notation the way Lean does needs, for every
//! declaration, the notation commands in effect there. This module is the
//! lexical half of that: it cuts a file into *commands* and reads the head of
//! each one. [`super::notation_scopes`] replays the scope commands on top of
//! it, and [`super::notation_env`] answers the query of the next stage.
//!
//! # Rules
//!
//! - Comments are blanked first (spaces, line breaks kept); string literals
//!   and character literals are kept. A doc comment (`/-- … -/`) is
//!   remembered with its lines, so that it can be attached to the command
//!   that follows it ([`DocComment`]).
//! - A command starts on a line that is at bracket depth 0 (`(`, `[`, `{`,
//!   counted outside string and character literals and `«…»` names), not
//!   inside a string literal, at column 0 (or indented: the scope and
//!   notation commands of [`starts_indented_command`], and after an indented
//!   command any line at its column or left of it), and whose first
//!   character can
//!   start a command (a letter, `_`, `@` or `#`) and whose first word does not
//!   continue the command before it (`where`, `with`, `deriving`, `then`,
//!   `else`, `fun`, `by`, `at`, `from`, `using`). Everything up to the next
//!   such line belongs to the command. Mathlib writes every command at
//!   column 0; another indented line is a continuation (a tactic
//!   `open … in`, a declaration inside `mutual`), and a line inside a
//!   bracket is never a command — so the `namespace $typeName` inside a
//!   ``(…)`` quotation of `Mathlib/Data/UInt.lean` is not one.
//! - The head of a command is read in Lean's order: a chain of prefix
//!   commands ending in `in` (`open … in`, `set_option … in`, `variable … in`,
//!   `omit … in`, `include … in`, `attribute … in`, `universe … in`,
//!   `unseal … in`), then the doc comment, the attribute lists `@[…]`, the
//!   modifiers (`private`, `protected`, `noncomputable`, `public`, `meta`,
//!   `partial`, `unsafe`, `nonrec`), the attribute kind (`scoped`,
//!   `scoped[NS]` or `scoped [NS]`, `local`) and the keyword. A command whose head holds no
//!   keyword (a line `open Foo in`, `@[simp]` or `scoped[NS]` of its own) is
//!   joined with the command after it.
//! - A notation-like command whose text is not complete yet (no `=>` with
//!   something after it, for a `syntax` no `: category`) takes the following
//!   commands while they do not start with a known command keyword, for at
//!   most [`MAX_HEADER_LINES`] lines: `notation:max` on one line and its items
//!   at column 0 on the next.
//!
//! # Representation of what stands in front of a keyword
//!
//! [`Head::in_prefixes`] keeps every `… in` prefix in order, the `open` ones
//! parsed ([`OpenDecl`]); [`Head::doc`] the doc comment (its lines and its
//! text); [`Head::attributes`] the text inside each `@[…]` (so an
//! `@[inherit_doc]` is visible and can be ignored); [`Head::modifiers`] the
//! modifiers; [`Head::attr_kind`] the attribute kind. [`Head::text`] is the
//! command from its keyword to its end, comments blanked, lines trimmed and
//! joined by one space; [`Head::prefix_text`] is what stands between the start
//! of the command and the keyword, in the same form.

use super::scan::top_level_word;

/// Lines a notation command whose text is incomplete may take from the
/// commands after it; see the module documentation.
pub(super) const MAX_HEADER_LINES: usize = 6;

/// Words that may stand between the attributes and the keyword of a command.
const MODIFIERS: [&str; 8] = [
    "private",
    "protected",
    "noncomputable",
    "public",
    "meta",
    "partial",
    "unsafe",
    "nonrec",
];

/// Commands other than `open` and `set_option` that may prefix a command
/// with `… in`.
const OTHER_IN_COMMANDS: [&str; 7] = [
    "variable",
    "omit",
    "include",
    "attribute",
    "universe",
    "unseal",
    "seal",
];

/// First words of a line that continue the command before it even at
/// column 0.
const CONTINUATION_WORDS: [&str; 10] = [
    "where", "with", "deriving", "then", "else", "fun", "by", "at", "from", "using",
];

/// Command keywords that end the search for the rest of an incomplete
/// notation command (besides the notation keywords themselves).
const STOP_KEYWORDS: [&str; 20] = [
    "theorem",
    "lemma",
    "def",
    "instance",
    "example",
    "structure",
    "class",
    "inductive",
    "abbrev",
    "namespace",
    "section",
    "end",
    "open",
    "variable",
    "universe",
    "attribute",
    "macro_rules",
    "elab_rules",
    "mutual",
    "set_option",
];

/// The keyword of a notation-like command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum CmdKind {
    Infix,
    Infixl,
    Infixr,
    Prefix,
    Postfix,
    Notation,
    Notation3,
    BinderPredicate,
    Syntax,
    Macro,
    Elab,
    DeclareSyntaxCat,
    /// `macro_rules`: adds no syntax, gives meaning to syntax.
    MacroRules,
    /// `elab_rules`: adds no syntax, gives meaning to syntax.
    ElabRules,
}

impl CmdKind {
    /// Every kind, in the order the reports list them.
    pub(super) const ALL: [CmdKind; 14] = [
        CmdKind::Infix,
        CmdKind::Infixl,
        CmdKind::Infixr,
        CmdKind::Prefix,
        CmdKind::Postfix,
        CmdKind::Notation,
        CmdKind::Notation3,
        CmdKind::BinderPredicate,
        CmdKind::Syntax,
        CmdKind::Macro,
        CmdKind::Elab,
        CmdKind::DeclareSyntaxCat,
        CmdKind::MacroRules,
        CmdKind::ElabRules,
    ];

    /// The Lean 4 keyword.
    pub(super) fn keyword(self) -> &'static str {
        match self {
            CmdKind::Infix => "infix",
            CmdKind::Infixl => "infixl",
            CmdKind::Infixr => "infixr",
            CmdKind::Prefix => "prefix",
            CmdKind::Postfix => "postfix",
            CmdKind::Notation => "notation",
            CmdKind::Notation3 => "notation3",
            CmdKind::BinderPredicate => "binder_predicate",
            CmdKind::Syntax => "syntax",
            CmdKind::Macro => "macro",
            CmdKind::Elab => "elab",
            CmdKind::DeclareSyntaxCat => "declare_syntax_cat",
            CmdKind::MacroRules => "macro_rules",
            CmdKind::ElabRules => "elab_rules",
        }
    }

    /// The kind whose keyword is `word`.
    pub(super) fn from_keyword(word: &str) -> Option<CmdKind> {
        CmdKind::ALL.into_iter().find(|k| k.keyword() == word)
    }

    /// Whether a command of this kind adds syntax (tokens or parsers). The
    /// two `_rules` commands only give meaning to syntax declared elsewhere.
    pub(super) fn adds_syntax(self) -> bool {
        !matches!(self, CmdKind::MacroRules | CmdKind::ElabRules)
    }
}

/// The attribute kind of a command (`Lean.AttributeKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum AttrKind {
    Global,
    Scoped,
    Local,
}

impl AttrKind {
    /// The name the inventory uses (`global`, `scoped`, `local`).
    pub(super) fn name(self) -> &'static str {
        match self {
            AttrKind::Global => "global",
            AttrKind::Scoped => "scoped",
            AttrKind::Local => "local",
        }
    }
}

/// The attribute kind as written in front of a keyword.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum AttrKindSyntax {
    /// Nothing written: global.
    #[default]
    None,
    /// `scoped`: stored under the current namespace.
    Scoped,
    /// `scoped[NS]` (Mathlib's `Mathlib/Tactic/ScopedNS.lean`): stored under
    /// `NS`, which is taken from the root (`with_weak_namespace _root_.NS`).
    ScopedIn(String),
    /// `local`.
    Local,
}

/// The argument of an `open` command (`Lean.Parser.Command.openDecl`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum OpenDecl {
    /// `open A B`: opens and activates every namespace.
    Simple(Vec<String>),
    /// `open scoped A B`: activates every namespace.
    Scoped(Vec<String>),
    /// `open A (x y)`: neither activates nor opens `A`.
    Only(String, Vec<String>),
    /// `open A hiding x y`: opens and activates `A` (as a command; as an
    /// `… in` prefix the parser does not activate it).
    Hiding(String, Vec<String>),
    /// `open A renaming x → y`: neither activates nor opens `A`.
    Renaming(String),
}

impl OpenDecl {
    /// The namespace names written in the declaration (not the names in a
    /// `hiding`, `renaming` or `(…)` list).
    pub(super) fn namespaces(&self) -> Vec<&str> {
        match self {
            OpenDecl::Simple(names) | OpenDecl::Scoped(names) => {
                names.iter().map(String::as_str).collect()
            }
            OpenDecl::Only(ns, _) | OpenDecl::Hiding(ns, _) | OpenDecl::Renaming(ns) => {
                vec![ns.as_str()]
            }
        }
    }
}

/// A command that prefixes another one with `… in`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum InPrefix {
    /// `open … in`.
    Open(OpenDecl),
    /// `set_option name value in`, as `name value`.
    SetOption(String),
    /// Any other `… in` prefix, as written without the `in`.
    Other(String),
}

/// A doc comment in the original source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DocComment {
    /// 0-based line of the `/--`.
    pub(super) start_line: usize,
    /// 0-based line of the closing `-/`.
    pub(super) end_line: usize,
    /// The comment as written, `/--` and `-/` included.
    pub(super) text: String,
}

/// Source text with its comments blanked.
#[derive(Clone, Debug, Default)]
pub(super) struct Blanked {
    /// The text; every character of a comment is a space, line breaks kept.
    pub(super) text: String,
    /// The doc comments, in order.
    pub(super) docs: Vec<DocComment>,
}

/// Replace every comment of `src` by spaces and remember the doc comments.
///
/// Block comments nest; `--` and `/-` inside a string literal are not
/// comments; the character literals `'"'` and `'\"'` do not start a string.
pub(super) fn blank_source(src: &str) -> Blanked {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut docs = Vec::new();
    let mut line = 0usize;
    let mut i = 0usize;
    let at = |k: usize| chars.get(k).copied();
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && at(i + 1) == Some('-') {
            let is_doc = at(i + 2) == Some('-') && at(i + 3) != Some('/');
            let start_line = line;
            let begin = i;
            let mut depth = 0usize;
            while i < chars.len() {
                if chars[i] == '/' && at(i + 1) == Some('-') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if chars[i] == '-' && at(i + 1) == Some('/') {
                    depth = depth.saturating_sub(1);
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if chars[i] == '\n' {
                        line += 1;
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                    i += 1;
                }
            }
            if is_doc {
                docs.push(DocComment {
                    start_line,
                    end_line: line,
                    text: chars[begin..i].iter().collect(),
                });
            }
            continue;
        }
        match c {
            '-' if at(i + 1) == Some('-') => {
                while i < chars.len() && chars[i] != '\n' {
                    out.push(' ');
                    i += 1;
                }
            }
            '\'' if (at(i + 1) == Some('"') && at(i + 2) == Some('\''))
                || (at(i + 1) == Some('\\')
                    && at(i + 2) == Some('"')
                    && at(i + 3) == Some('\'')) =>
            {
                let len = if at(i + 1) == Some('\\') { 4 } else { 3 };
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
                    if d == '\n' {
                        line += 1;
                    } else if d == '\\' {
                        if let Some(escaped) = at(i) {
                            if escaped == '\n' {
                                line += 1;
                            }
                            out.push(escaped);
                            i += 1;
                        }
                    } else if d == '"' {
                        break;
                    }
                }
            }
            _ => {
                if c == '\n' {
                    line += 1;
                }
                out.push(c);
                i += 1;
            }
        }
    }
    Blanked { text: out, docs }
}

/// Whether `c` may continue an identifier (Lean's `isIdRest`, approximated
/// by Unicode alphanumerics, as in [`super::scan::is_ident_char`]).
fn is_id_rest(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '\'' | '!' | '?')
}

/// Where a line of blanked text starts, lexically.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct LineState {
    /// The line starts inside a string literal.
    pub(super) in_string: bool,
    /// Number of `(`, `[`, `{` open at the start of the line.
    pub(super) depth: usize,
}

/// The state at the start of every line of `text` (blanked).
pub(super) fn line_states(text: &str) -> Vec<LineState> {
    let chars: Vec<char> = text.chars().collect();
    let mut states = vec![LineState::default()];
    let mut in_string = false;
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            states.push(LineState { in_string, depth });
            i += 1;
            continue;
        }
        if in_string {
            if c == '\\' {
                if chars.get(i + 1) == Some(&'\n') {
                    states.push(LineState {
                        in_string: true,
                        depth,
                    });
                }
                i += 2;
                continue;
            }
            if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => in_string = true,
            '\u{AB}' => {
                // `«…»` on one line.
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '\u{BB}' && chars[j] != '\n' {
                    j += 1;
                }
                if chars.get(j) == Some(&'\u{BB}') {
                    i = j + 1;
                    continue;
                }
            }
            '\'' if i == 0 || !is_id_rest(chars[i - 1]) => {
                if let Some(len) = char_literal_len(&chars[i..]) {
                    i += len;
                    continue;
                }
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    states
}

/// Length of the character literal at the start of `chars`, if one starts
/// there: `'c'`, `'\n'`, `'\x41'`, `'\u{2200}'`.
fn char_literal_len(chars: &[char]) -> Option<usize> {
    match (chars.get(1), chars.get(2)) {
        (Some('\\'), _) => (3..chars.len().min(12))
            .find(|&k| chars[k] == '\'')
            .map(|k| k + 1),
        (Some(c), Some('\'')) if *c != '\'' && *c != '\n' => Some(3),
        _ => None,
    }
}

/// The head of a command; see the module documentation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Head {
    /// The `… in` prefixes, in order.
    pub(super) in_prefixes: Vec<InPrefix>,
    /// The doc comment in front of the command.
    pub(super) doc: Option<DocComment>,
    /// The text inside each attribute list `@[…]`, in order.
    pub(super) attributes: Vec<String>,
    /// The modifiers, in order.
    pub(super) modifiers: Vec<String>,
    /// The attribute kind as written.
    pub(super) attr_kind: AttrKindSyntax,
    /// The keyword (`notation`, `namespace`, `theorem`, `#check`, …); empty
    /// when the command has none.
    pub(super) keyword: String,
    /// 0-based line of the keyword.
    pub(super) keyword_line: usize,
    /// The command from its keyword to its end: comments blanked, lines
    /// trimmed and joined by one space.
    pub(super) text: String,
    /// What stands in front of the keyword, in the same form.
    pub(super) prefix_text: String,
}

impl Head {
    /// The notation kind of the command, if it is notation-like.
    pub(super) fn notation_kind(&self) -> Option<CmdKind> {
        CmdKind::from_keyword(&self.keyword)
    }

    /// What follows the keyword, trimmed.
    pub(super) fn after_keyword(&self) -> &str {
        self.text
            .get(self.keyword.len()..)
            .map(str::trim)
            .unwrap_or("")
    }
}

/// One command of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Command {
    /// 0-based first line (its first prefix, attribute or keyword; a doc
    /// comment in front of it is in [`Head::doc`]).
    pub(super) start: usize,
    /// 0-based last non-blank line.
    pub(super) end: usize,
    /// The head.
    pub(super) head: Head,
}

/// The commands of a file, in order, with the blanked text they came from.
#[derive(Clone, Debug, Default)]
pub(super) struct FileCommands {
    /// The commands.
    pub(super) commands: Vec<Command>,
    /// Number of lines of the file.
    pub(super) lines: usize,
}

impl FileCommands {
    /// Index of the command that line `line` (0-based) belongs to: the last
    /// command that starts at or before it. `None` before the first command.
    pub(super) fn command_at(&self, line: usize) -> Option<usize> {
        let after = self.commands.partition_point(|c| c.start <= line);
        after.checked_sub(1)
    }
}

/// Whether line `trimmed` (at column 0, depth 0) may start a command.
fn can_start(trimmed: &str) -> bool {
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    if !(first.is_alphabetic() || matches!(first, '_' | '@' | '#' | '\u{AB}')) {
        return false;
    }
    let word_end = trimmed
        .find(|c: char| !(is_id_rest(c) || c == '.'))
        .unwrap_or(trimmed.len());
    let word = &trimmed[..word_end];
    // `deriving instance … for …` is a command; a `deriving` clause of a
    // structure or inductive on its own line is not.
    let deriving_command =
        word == "deriving" && trimmed[word_end..].split_whitespace().next() == Some("instance");
    deriving_command || !CONTINUATION_WORDS.contains(&word)
}

/// Number of white-space characters `line` starts with.
fn indent_width(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).count()
}

/// Whether an indented line (at depth 0, outside strings) starts a scope or
/// notation command anyway: its first word, after modifiers and an
/// attribute kind, is `namespace`, `section`, `end`, `mutual` or a notation
/// keyword (not followed by `:=`, `: `, `=`, `,` or `)`, so that a structure
/// field named `prefix` is not one; a scope command is followed by nothing,
/// a name or a comment), or it is an `open` without a top-level `in` (a tactic or
/// term `open … in` always has one). Some dependencies (`Cli`) indent the
/// commands inside a `section`.
fn starts_indented_command(trimmed: &str) -> bool {
    let mut rest = trimmed;
    loop {
        let end = rest
            .find(|c: char| !(is_id_rest(c) || c == '.'))
            .unwrap_or(rest.len());
        let word = &rest[..end];
        let after = rest[end..].trim_start();
        if MODIFIERS.contains(&word) || word == "local" {
            rest = after;
            continue;
        }
        if word == "scoped" {
            rest = match after
                .strip_prefix('[')
                .and_then(|r| r.find(']').map(|at| &r[at + 1..]))
            {
                Some(r) => r.trim_start(),
                None => after,
            };
            continue;
        }
        return match word {
            // A scope command is followed by nothing or a name (so that
            // `end (lineAfter := true)`, a structure field, is not one).
            "namespace" | "section" | "end" | "mutual" => after
                .chars()
                .next()
                .is_none_or(|c| c.is_alphabetic() || matches!(c, '_' | '\u{AB}' | '-')),
            "open" => top_level_word(trimmed, "in").is_none(),
            _ if CmdKind::from_keyword(word).is_some() => {
                let typed_field = after
                    .strip_prefix(':')
                    .is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace));
                !(typed_field
                    || after.starts_with(":=")
                    || after.starts_with('=')
                    || after.starts_with(',')
                    || after.starts_with(')'))
            }
            _ => false,
        };
    }
}

/// Cut the source text `src` into commands.
pub(super) fn file_commands(src: &str) -> FileCommands {
    let blanked = blank_source(src);
    let lines: Vec<&str> = blanked.text.split('\n').collect();
    let original: Vec<&str> = src.split('\n').collect();
    let states = line_states(&blanked.text);
    // Column of the last command start: after an indented command, a line
    // at that column or left of it starts the next command.
    let mut column = 0usize;
    let mut starts: Vec<usize> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let state = states.get(i).copied().unwrap_or_default();
        let trimmed = line.trim();
        if state.in_string || state.depth != 0 || !can_start(trimmed) {
            continue;
        }
        let indent = original.get(i).map_or(0, |l| indent_width(l));
        if indent == 0 || starts_indented_command(trimmed) || (column > 0 && indent <= column) {
            starts.push(i);
            column = indent;
        }
    }
    let mut commands: Vec<Command> = Vec::new();
    let mut k = 0usize;
    while k < starts.len() {
        let start = starts[k];
        let mut next = k + 1;
        loop {
            let stop = starts.get(next).copied().unwrap_or(lines.len());
            let end = last_non_blank(&lines, start, stop);
            let head = read_head(&lines, start, end);
            let joins_next = head.keyword.is_empty() && next < starts.len();
            let incomplete = head
                .notation_kind()
                .is_some_and(|kind| !is_complete(kind, head.after_keyword()));
            let takes_next = incomplete
                && next < starts.len()
                && starts[next] <= end + MAX_HEADER_LINES
                && !is_stop_line(lines[starts[next]].trim());
            if joins_next || takes_next {
                next += 1;
                continue;
            }
            let mut head = head;
            head.doc = doc_before(&blanked.docs, &lines, start);
            commands.push(Command { start, end, head });
            break;
        }
        k = next;
    }
    FileCommands {
        commands,
        lines: lines.len(),
    }
}

/// Index of the last non-blank line in `start..stop` (at least `start`).
fn last_non_blank(lines: &[&str], start: usize, stop: usize) -> usize {
    (start..stop.min(lines.len()))
        .rev()
        .find(|&i| !lines[i].trim().is_empty())
        .unwrap_or(start)
}

/// Whether a line that starts a command ends the search for the rest of an
/// incomplete notation command.
fn is_stop_line(trimmed: &str) -> bool {
    let word_end = trimmed
        .find(|c: char| !(is_id_rest(c) || c == '.'))
        .unwrap_or(trimmed.len());
    let word = &trimmed[..word_end];
    trimmed.starts_with("@[")
        || STOP_KEYWORDS.contains(&word)
        || matches!(word, "scoped" | "local")
        || CmdKind::from_keyword(word).is_some()
}

/// The doc comment that ends right before line `start` (only blank lines
/// between), or on line `start` itself in front of the command.
fn doc_before(docs: &[DocComment], lines: &[&str], start: usize) -> Option<DocComment> {
    let after = docs.partition_point(|d| d.end_line <= start);
    let doc = docs.get(after.checked_sub(1)?)?;
    let between_blank =
        (doc.end_line + 1..start).all(|i| lines.get(i).is_none_or(|l| l.trim().is_empty()));
    between_blank.then(|| doc.clone())
}

/// A position in the lines of a command.
#[derive(Clone, Copy, Debug)]
struct Pos {
    line: usize,
    col: usize,
}

/// Reads the head of the command on lines `start..=end`.
struct HeadReader<'a> {
    lines: &'a [&'a str],
    end: usize,
    pos: Pos,
}

impl<'a> HeadReader<'a> {
    /// The rest of the current line.
    fn rest(&self) -> &'a str {
        self.lines
            .get(self.pos.line)
            .and_then(|l| l.get(self.pos.col..))
            .unwrap_or("")
    }

    /// Skip white space, also across lines. `false` at the end of the
    /// command.
    fn skip_space(&mut self) -> bool {
        loop {
            let rest = self.rest();
            let trimmed = rest.trim_start();
            if !trimmed.is_empty() {
                self.pos.col += rest.len() - trimmed.len();
                return true;
            }
            if self.pos.line >= self.end {
                return false;
            }
            self.pos = Pos {
                line: self.pos.line + 1,
                col: 0,
            };
        }
    }

    /// The text from the current position to the end of the command, lines
    /// joined by `\n`.
    fn remaining(&self) -> String {
        let mut text = String::from(self.rest());
        for line in self.lines.iter().take(self.end + 1).skip(self.pos.line + 1) {
            text.push('\n');
            text.push_str(line);
        }
        text
    }

    /// Move forward by `bytes` bytes of [`HeadReader::remaining`].
    fn advance(&mut self, bytes: usize) {
        let mut left = bytes;
        loop {
            let rest_len = self.rest().len();
            if left <= rest_len {
                self.pos.col += left;
                return;
            }
            if self.pos.line >= self.end {
                self.pos.col += rest_len;
                return;
            }
            left -= rest_len + 1;
            self.pos = Pos {
                line: self.pos.line + 1,
                col: 0,
            };
        }
    }

    /// The word at the current position (identifier characters and `.`; a
    /// leading `#` is part of it), without moving.
    fn peek_word(&self) -> &'a str {
        let rest = self.rest();
        let body = rest.strip_prefix('#').unwrap_or(rest);
        let len = body
            .find(|c: char| !(is_id_rest(c) || c == '.'))
            .unwrap_or(body.len());
        &rest[..len + (rest.len() - body.len())]
    }
}

/// Text from `from` to `to` (exclusive) of the command's lines, lines
/// trimmed and joined by one space.
fn joined_between(lines: &[&str], from: Pos, to: Pos) -> String {
    let mut parts = Vec::new();
    let last = to.line.min(lines.len().saturating_sub(1));
    for (index, line) in lines.iter().enumerate().take(last + 1).skip(from.line) {
        let begin = if index == from.line { from.col } else { 0 };
        let finish = if index == to.line { to.col } else { line.len() };
        if let Some(piece) = line.get(begin..finish.max(begin)) {
            let piece = piece.trim();
            if !piece.is_empty() {
                parts.push(piece);
            }
        }
    }
    parts.join(" ")
}

/// Read the head of the command on lines `start..=end` (blanked).
fn read_head(lines: &[&str], start: usize, end: usize) -> Head {
    let mut reader = HeadReader {
        lines,
        end,
        pos: Pos {
            line: start,
            col: 0,
        },
    };
    let begin = reader.pos;
    let mut head = Head::default();
    while reader.skip_space() {
        let rest = reader.rest();
        if rest.starts_with("@[") {
            let remaining = reader.remaining();
            let Some(close) = attribute_end(&remaining) else {
                break;
            };
            head.attributes
                .push(collapse(&remaining[2..close.saturating_sub(1)]));
            reader.advance(close);
            continue;
        }
        let word = reader.peek_word();
        if word.is_empty() {
            // Something that is not a word (`«name»`, an operator): the
            // command has no keyword this reader knows, but it has a start.
            head.keyword = rest.chars().next().map(String::from).unwrap_or_default();
            break;
        }
        match word {
            "open" => {
                let remaining = reader.remaining();
                match top_level_word(&remaining, "in") {
                    Some(at) => {
                        let decl = parse_open(&remaining["open".len()..at]);
                        head.in_prefixes.push(InPrefix::Open(decl));
                        reader.advance(at + "in".len());
                        continue;
                    }
                    None => {
                        head.keyword = word.to_string();
                        break;
                    }
                }
            }
            "set_option" => {
                let remaining = reader.remaining();
                let mut words = remaining["set_option".len()..].split_whitespace();
                let (name, value, word_in) = (words.next(), words.next(), words.next());
                if let (Some(name), Some(value), Some("in")) = (name, value, word_in) {
                    let at = top_level_word(&remaining, "in").unwrap_or(remaining.len());
                    head.in_prefixes
                        .push(InPrefix::SetOption(format!("{name} {value}")));
                    reader.advance(at + "in".len());
                    continue;
                }
                head.keyword = word.to_string();
                break;
            }
            _ if OTHER_IN_COMMANDS.contains(&word) => {
                let remaining = reader.remaining();
                match top_level_word(&remaining, "in") {
                    Some(at) => {
                        head.in_prefixes
                            .push(InPrefix::Other(collapse(&remaining[..at])));
                        reader.advance(at + "in".len());
                        continue;
                    }
                    None => {
                        head.keyword = word.to_string();
                        break;
                    }
                }
            }
            _ if MODIFIERS.contains(&word) => {
                head.modifiers.push(word.to_string());
                reader.advance(word.len());
            }
            "scoped" => {
                reader.advance(word.len());
                // `scoped [NS]` with a space is legal too.
                let rest = reader.rest();
                let gap = rest.len() - rest.trim_start().len();
                if rest.trim_start().starts_with('[') {
                    reader.advance(gap);
                }
                let rest = reader.rest();
                if let Some(inner) = rest.strip_prefix('[') {
                    if let Some(close) = inner.find(']') {
                        let ns = inner[..close].trim();
                        let ns = ns.strip_prefix("_root_.").unwrap_or(ns);
                        head.attr_kind = AttrKindSyntax::ScopedIn(ns.to_string());
                        reader.advance(close + 2);
                        continue;
                    }
                }
                head.attr_kind = AttrKindSyntax::Scoped;
            }
            "local" => {
                reader.advance(word.len());
                head.attr_kind = AttrKindSyntax::Local;
            }
            _ => {
                head.keyword = word.to_string();
                break;
            }
        }
    }
    let keyword_pos = reader.pos;
    head.prefix_text = joined_between(lines, begin, keyword_pos);
    if !head.keyword.is_empty() {
        head.keyword_line = keyword_pos.line;
        let finish = Pos {
            line: end,
            col: lines.get(end).map_or(0, |l| l.len()),
        };
        head.text = joined_between(lines, keyword_pos, finish);
    } else {
        head.keyword_line = end;
    }
    head
}

/// Byte index after the `]` that closes the attribute list `@[` at the start
/// of `text`.
fn attribute_end(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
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
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// `text` with every run of white space replaced by one space, trimmed.
pub(super) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One token of an `open` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
enum OpenToken {
    Word(String),
    /// A parenthesized group, with the words inside.
    Group(Vec<String>),
    /// Anything else (`→`, `,`).
    Other,
}

/// The tokens of the text after `open`.
fn open_tokens(text: &str) -> Vec<OpenToken> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some(&(index, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '(' {
            let mut depth = 0usize;
            let mut end = text.len();
            for (j, d) in chars.by_ref() {
                if d == '(' {
                    depth += 1;
                } else if d == ')' {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = j;
                        break;
                    }
                }
            }
            let inner = text.get(index + 1..end).unwrap_or("");
            tokens.push(OpenToken::Group(
                inner.split_whitespace().map(str::to_string).collect(),
            ));
        } else if is_id_rest(c) || c == '\u{AB}' || c == '.' {
            let mut end = text.len();
            let mut in_quote = false;
            while let Some(&(j, d)) = chars.peek() {
                if d == '\u{AB}' {
                    in_quote = true;
                } else if d == '\u{BB}' {
                    in_quote = false;
                } else if !(in_quote || is_id_rest(d) || d == '.') {
                    end = j;
                    break;
                }
                chars.next();
            }
            tokens.push(OpenToken::Word(text[index..end].to_string()));
        } else {
            chars.next();
            tokens.push(OpenToken::Other);
        }
    }
    tokens
}

/// Parse the text after `open` (and before `in`, if any).
pub(super) fn parse_open(text: &str) -> OpenDecl {
    let tokens = open_tokens(text);
    let words = |tokens: &[OpenToken]| -> Vec<String> {
        tokens
            .iter()
            .filter_map(|t| match t {
                OpenToken::Word(w) => Some(w.clone()),
                _ => None,
            })
            .collect()
    };
    match tokens.as_slice() {
        [OpenToken::Word(first), rest @ ..] if first == "scoped" => OpenDecl::Scoped(words(rest)),
        [OpenToken::Word(ns), OpenToken::Word(kw), rest @ ..] if kw == "hiding" => {
            OpenDecl::Hiding(ns.clone(), words(rest))
        }
        [OpenToken::Word(ns), OpenToken::Word(kw), ..] if kw == "renaming" => {
            OpenDecl::Renaming(ns.clone())
        }
        [OpenToken::Word(ns), OpenToken::Group(ids), ..] => OpenDecl::Only(ns.clone(), ids.clone()),
        _ => OpenDecl::Simple(words(&tokens)),
    }
}

/// A token of notation-command text, for [`is_complete`] and [`atoms`].
#[derive(Clone, Debug, PartialEq, Eq)]
enum CmdToken {
    Str(String),
    Ident(String),
    Punct(String),
}

/// Lex notation-command text: string literals, identifiers, `=>`, `:=` and
/// single characters.
fn cmd_tokens(text: &str) -> Vec<CmdToken> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '"' {
            let mut value = String::new();
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    value.push(match chars[i + 1] {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                    i += 2;
                } else {
                    value.push(chars[i]);
                    i += 1;
                }
            }
            i += 1;
            tokens.push(CmdToken::Str(value));
        } else if c.is_alphabetic() || c == '_' || c == '\u{AB}' {
            let start = i;
            while i < chars.len()
                && (is_id_rest(chars[i])
                    || chars[i] == '.'
                    || chars[i] == '\u{AB}'
                    || chars[i] == '\u{BB}')
            {
                i += 1;
            }
            tokens.push(CmdToken::Ident(chars[start..i].iter().collect()));
        } else if (c == '=' && chars.get(i + 1) == Some(&'>'))
            || (c == ':' && chars.get(i + 1) == Some(&'='))
        {
            tokens.push(CmdToken::Punct(chars[i..i + 2].iter().collect()));
            i += 2;
        } else {
            tokens.push(CmdToken::Punct(c.to_string()));
            i += 1;
        }
    }
    tokens
}

/// Whether the text after the keyword of a notation command of kind `kind`
/// is complete: a top-level `=>` with something after it; for `syntax`, a
/// final `: category` (or `name := …` for a syntax abbreviation);
/// `declare_syntax_cat` is always complete.
pub(super) fn is_complete(kind: CmdKind, after_keyword: &str) -> bool {
    let mut tokens = vec![CmdToken::Ident(kind.keyword().to_string())];
    tokens.extend(cmd_tokens(after_keyword));
    let mut depth = 0isize;
    for (index, token) in tokens.iter().enumerate() {
        match token {
            CmdToken::Punct(p) if matches!(p.as_str(), "(" | "[" | "{") => depth += 1,
            CmdToken::Punct(p) if matches!(p.as_str(), ")" | "]" | "}") => depth -= 1,
            CmdToken::Punct(p) if p == "=>" && depth == 0 => return index + 1 < tokens.len(),
            _ => {}
        }
    }
    match kind {
        CmdKind::DeclareSyntaxCat | CmdKind::MacroRules | CmdKind::ElabRules => true,
        CmdKind::Syntax => {
            let n = tokens.len();
            if n >= 3
                && matches!(&tokens[1], CmdToken::Ident(_))
                && tokens[2] == CmdToken::Punct(":=".into())
            {
                return n > 3;
            }
            n >= 3
                && tokens[n - 2] == CmdToken::Punct(":".into())
                && matches!(&tokens[n - 1], CmdToken::Ident(_))
                && tokens[1..n - 2]
                    .iter()
                    .any(|t| matches!(t, CmdToken::Str(_) | CmdToken::Ident(_)))
        }
        _ => false,
    }
}

/// The atoms of a notation command: the string literals of its syntax part
/// (before the top-level `=>`; the whole text for `syntax` and
/// `declare_syntax_cat`), trimmed, empty ones left out.
pub(super) fn atoms(kind: CmdKind, text: &str) -> Vec<String> {
    let mut atoms = Vec::new();
    let mut depth = 0isize;
    let whole = matches!(kind, CmdKind::Syntax | CmdKind::DeclareSyntaxCat);
    for token in cmd_tokens(text) {
        match token {
            CmdToken::Punct(p) if matches!(p.as_str(), "(" | "[" | "{") => depth += 1,
            CmdToken::Punct(p) if matches!(p.as_str(), ")" | "]" | "}") => depth -= 1,
            CmdToken::Punct(p) if p == "=>" && depth == 0 && !whole => break,
            CmdToken::Str(s) => {
                let s = s.trim();
                if !s.is_empty() {
                    atoms.push(s.to_string());
                }
            }
            _ => {}
        }
    }
    atoms
}
