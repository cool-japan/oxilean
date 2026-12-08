//! Reading the leaves of an expected tree back from the source with the token reader.
//!
//! The canonical tree text has no positions. What a tree claims about the source is the order of
//! its leaves: from the start of the command (or of the probe input, after Lean's leading
//! `whitespace`), [`token_fn`] with the command's token table must cut the source exactly at the
//! leaves' boundaries, only trivia may lie between two leaves, and the last leaf must end where
//! the command ends (a probe: where the input ends, after trailing trivia).
//!
//! # The rule, fixed before the first run
//!
//! A leaf is read by the token reader, with its text and its start position compared, except:
//!
//! * **R1** a leaf with empty text (the identifier of `hygieneInfo`, an empty atom) has no width
//!   and is not read;
//! * **R2** the leaves made by the primitives that read raw characters instead of tokens
//!   (`grammar::natives`, `primitives.tsv`): the atoms of a node of kind
//!   `Lean.Parser.Command.commentBody`, every leaf below a node of kind
//!   `Lean.Parser.Command.versoCommentBody`, and the atoms of a node of kind
//!   `interpolatedStrLitKind` (the pieces of `interpolatedStrNoAntiquot`) are matched by text: at
//!   the end of the previous leaf, or else after the trivia following it;
//! * **R3** a leaf right after a `.` atom, with nothing between, is read as Lean's projection
//!   parsers read it: `fieldIdxFn` when it starts with a digit, `rawIdentFn` when it starts like
//!   an identifier (the same choice as the token oracle's stream reader, `tests/token/replay.rs`);
//! * **R4** every alternative of a `choice` node is read from the same position and must end at
//!   the same position;
//! * **R5** in a command with a parse error, the leaves after the first `<missing>` are not
//!   gated (Lean's recovery skips text that no tree holds), nor is the end of the command;
//! * **R6** (removed by W8's gatekeeper, R13): there is no leniency for `open … in`; the caller
//!   gives the token table with the tokens the inner open declarations activate at parse time
//!   (`withOpenDeclFnCore`: `openSimple` and `openScoped`).
//!
//! # Amendments after the first run (each one a reading of Lean's source, not a tolerance)
//!
//! * **R2a** the leaves below `versoCommentBody` come from Lean's Verso parser and are not
//!   substrings of the source (a code span drops one space at each side, a code line drops the
//!   comment's indentation): the subtree is read as one region, from the end of the previous leaf
//!   to the end of the comment block as `finishCommentBlock` finds it (nested `/-` … `-/`
//!   counted; the closing `-/` included when it is the body's last leaf, read after it
//!   otherwise). Strict since W8's gatekeeper (R13): the leaves' characters other than
//!   whitespace equal the region's, each leaf is found where the previous one ended (a run of
//!   whitespace in a leaf against a run at least as long in the region: Verso only drops
//!   whitespace), and two leaves never meet inside a word;
//! * **R2b** the second atom of `Lean.Parser.Term.doubleQuotedName` (`"`" >> checkNoWsBefore >>
//!   rawCh '`' >> ident`, `Lean/Parser/Term.lean`) is read by `rawCh`, not by the token reader:
//!   matched by text at the end of the previous leaf;
//! * **R2c** `docCommentOpen` (`Lean/Parser/Term.lean`) keeps the whitespace after `/--` or `/-!`
//!   as the opener's trailing text and cuts off a comment that follows it: the body of a plain
//!   doc comment starts at the end of the opener or after whitespace characters, never after a
//!   comment (R2's "after the trivia" stays for the pieces of an interpolated string only);
//! * **R5a** in a command with a parse error, a leaf whose reading fails with that command's
//!   parse-error message while its text stands at the position is where Lean's own read stopped
//!   (`docCommentOpen` reads `/--` with `symbolFn`, whose trailing whitespace meets a tab): it
//!   counts as the first `<missing>` of R5;
//!
//! # Amendments after the first corpus run (task 2.1)
//!
//! Added after the first leaf pass over the whole gold dump (442,254 commands aligned, 633 with
//! a failure, 197 with an `open … in` mismatch), each one a reading of Lean's source and given
//! by a rule on the data, not by a list of failures:
//!
//! * **R3a** the atom of a `fieldIdx` node is read by `fieldIdxFn` wherever it stands, not only
//!   after a `.` atom: the `fieldIdx` parser reads with `fieldIdxFn` (`Lean/Parser/Term.lean`),
//!   as in `structInstLVal` (`{ 1.arr := … }`) and after `|>.`.
//! * **R2d** (R2 for parsers outside the toolchain's primitives): the leaves below a node whose
//!   parser reaches a parser with its own function that takes no parser argument (the
//!   `opaque.tsv` of the grammar dump: Mathlib's cross-reference tags, ProofWidgets' JSX text,
//!   `Lean.Html` raw symbols) are matched by text, like the pieces of an interpolated string.
//!   The caller gives the kinds ([`Source::set_raw_kinds`]); the study fixtures have none.
//!   This is a relaxation: every leaf below such a node, including the terms embedded in a JSX
//!   or HTML literal, is checked by text and position only, not by the token reader.
//!
//! Nothing else is exempt; a synthetic atom (text not in the source) is a failure.

// Shared by `study_fixtures` and `study_faults`, which use different parts.
#![allow(dead_code)]

use oxilean_syntax::canon::read_tree;
use oxilean_syntax::name::{is_id_begin_escape, is_id_first, Name};
use oxilean_syntax::parser::{
    run_parser_fn, EmptyEnv, InputContext, ParserContext, ParserFn, ParserModuleContext,
    ParserState,
};
use oxilean_syntax::syntax::{BytePos, Syntax};
use oxilean_syntax::token::classes::is_digit;
use oxilean_syntax::token::leaves::field_idx_fn;
use oxilean_syntax::token::{raw_ident_fn, token_fn, whitespace, TokenTable};
use std::collections::BTreeSet;
use std::sync::Arc;

/// A leaf or a structure of leaves, in tree order.
#[derive(Clone, Debug)]
pub enum Item {
    /// An atom or identifier, with the way it is read.
    Leaf { text: String, how: How },
    /// `<missing>`.
    Missing,
    /// The leaves of a `versoCommentBody` (R2a).
    Verso(Vec<String>),
    /// The alternatives of a `choice` node.
    Choice(Vec<Vec<Item>>),
}

/// How a leaf is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// By the token reader (R3 after a `.`).
    Token,
    /// By text, the body of a plain doc comment (R2, R2c): at the end of the opener or after the
    /// whitespace characters `docCommentOpen` kept as the opener's trailing text.
    CommentBody,
    /// By text, a piece of an interpolated string (R2): at the end of the previous leaf or after
    /// the trivia following it.
    InterpolatedPiece,
    /// By text, the character `rawCh` reads (R2b): at the end of the previous leaf only.
    RawCh,
    /// By `fieldIdxFn` (R3a): the atom of a `fieldIdx` node, wherever it stands.
    FieldIdx,
    /// By text, a leaf below a node whose parser reaches a parser of its own function that
    /// takes no parser (R2d, given by [`Source::set_raw_kinds`]): at the end of the previous
    /// leaf or after the trivia following it.
    RawText,
}

fn kind_is(kind: &Name, text: &str) -> bool {
    *kind == Name::dotted(text)
}

/// The node kinds of R2d: the kinds of the parsers that reach an opaque parser function
/// (`raw`), and the kinds every ordinary parser builds (`grammar`: the kinds of the parser
/// records and the literal kinds of the token functions). Below a raw kind, a leaf whose nearest
/// node (`null` nodes skipped) has a kind outside `grammar` was built by the opaque function
/// itself and is read by text; every other leaf is read by the normal rules.
#[derive(Clone, Debug, Default)]
pub struct RawKinds {
    /// Kinds of the parsers that reach an opaque parser function.
    pub raw: BTreeSet<Name>,
    /// Kinds of the parser records and literal kinds.
    pub grammar: BTreeSet<Name>,
}

/// The literal kinds the token functions build (`str`, `num`, …): ordinary leaves.
pub const LITERAL_KINDS: [&str; 9] = [
    "str",
    "num",
    "scientific",
    "char",
    "name",
    "ident",
    "fieldIdx",
    "hygieneInfo",
    "interpolatedStrLitKind",
];

fn flatten_into(stx: &Syntax, how: How, raw_kinds: &RawKinds, out: &mut Vec<Item>) {
    flatten_rec(stx, how, false, raw_kinds, out);
}

fn flatten_rec(stx: &Syntax, how: How, in_raw: bool, raw_kinds: &RawKinds, out: &mut Vec<Item>) {
    match stx {
        Syntax::Missing => out.push(Item::Missing),
        Syntax::Atom(a) => out.push(Item::Leaf {
            text: a.val.to_string(),
            how,
        }),
        Syntax::Ident(i) => out.push(Item::Leaf {
            text: i.raw_val.to_string(),
            how,
        }),
        Syntax::Node(n) => {
            if kind_is(&n.kind, "choice") {
                let alts = n
                    .args
                    .iter()
                    .map(|a| {
                        let mut v = Vec::new();
                        flatten_rec(a, how, in_raw, raw_kinds, &mut v);
                        v
                    })
                    .collect();
                out.push(Item::Choice(alts));
                return;
            }
            if kind_is(&n.kind, "Lean.Parser.Command.versoCommentBody") {
                let mut leaves = Vec::new();
                verso_leaves(stx, &mut leaves);
                out.push(Item::Verso(leaves));
                return;
            }
            let in_raw = in_raw || raw_kinds.raw.contains(&n.kind);
            let is_null = kind_is(&n.kind, "null");
            // A node of the opaque function's own (not a kind of an ordinary parser): its leaves
            // are read by text; a `null` node keeps the reading of its parent.
            let below = if is_null {
                how
            } else if in_raw && how != How::RawText && !raw_kinds.grammar.contains(&n.kind) {
                How::RawText
            } else if in_raw && how == How::RawText && raw_kinds.grammar.contains(&n.kind) {
                How::Token
            } else {
                how
            };
            let raw_atoms = if kind_is(&n.kind, "Lean.Parser.Command.commentBody") {
                Some(How::CommentBody)
            } else if kind_is(&n.kind, "interpolatedStrLitKind") {
                Some(How::InterpolatedPiece)
            } else {
                None
            };
            let double_quoted = kind_is(&n.kind, "Lean.Parser.Term.doubleQuotedName");
            let field_idx = kind_is(&n.kind, "fieldIdx");
            for (k, a) in n.args.iter().enumerate() {
                let h = match (a, raw_atoms) {
                    (Syntax::Atom(_), Some(raw)) if below == How::Token => raw,
                    (Syntax::Atom(_), None) if below == How::Token && double_quoted && k == 1 => {
                        How::RawCh
                    }
                    (Syntax::Atom(_), None) if below == How::Token && field_idx => How::FieldIdx,
                    _ => below,
                };
                flatten_rec(a, h, in_raw, raw_kinds, out);
            }
        }
    }
}

fn verso_leaves(stx: &Syntax, out: &mut Vec<String>) {
    match stx {
        Syntax::Atom(a) => out.push(a.val.to_string()),
        Syntax::Ident(i) => out.push(i.raw_val.to_string()),
        Syntax::Node(n) => n.args.iter().for_each(|a| verso_leaves(a, out)),
        Syntax::Missing => {}
    }
}

/// The end of a comment block whose opener ends at `from` (`finishCommentBlock`, nesting 1):
/// the position of its closing `-/`.
fn comment_block_end(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 1usize;
    let mut i = from;
    while i + 1 < bytes.len() {
        match (bytes[i], bytes[i + 1]) {
            (b'-', b'/') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
                i += 2;
            }
            (b'/', b'-') => {
                depth += 1;
                i += 2;
            }
            _ => i += 1,
        }
    }
    None
}

/// Lean's `Char.isWhitespace` (space, tab, carriage return, newline).
fn lean_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// R2a, strict: the leaves of a `versoCommentBody` against the region they come from.
///
/// 1. The characters other than whitespace of the leaves **equal** those of the region.
/// 2. The leaves, one after the other, are found in the region from its start: their characters
///    other than whitespace in order, each run of whitespace of the leaves against a run of the
///    region that is at least as long (Verso drops one space at each side of a code span and the
///    comment's indentation of a code line; it never adds whitespace), the region's whitespace
///    between two characters of the leaves skipped; only whitespace may follow the last leaf.
/// 3. Two leaves never meet inside a word: where one ends and the next begins with no whitespace
///    between, the characters on both sides are not both alphanumeric.
fn verso_region_matches(leaves: &[String], region: &str) -> Result<(), String> {
    let ours: String = leaves
        .iter()
        .flat_map(|l| l.chars())
        .filter(|c| !lean_ws(*c))
        .collect();
    let theirs: String = region.chars().filter(|c| !lean_ws(*c)).collect();
    if ours != theirs {
        return Err("the characters other than whitespace differ".to_owned());
    }
    // The characters of the leaves, each with whether it begins a leaf.
    let mut l: Vec<char> = Vec::new();
    let mut begins: Vec<bool> = Vec::new();
    for leaf in leaves {
        for (k, c) in leaf.chars().enumerate() {
            l.push(c);
            begins.push(k == 0);
        }
    }
    let r: Vec<char> = region.chars().collect();
    let (mut i, mut at) = (0usize, 0usize);
    while i < l.len() {
        if lean_ws(l[i]) {
            let mut k = 0usize;
            while i < l.len() && lean_ws(l[i]) {
                i += 1;
                k += 1;
            }
            let mut m = 0usize;
            while at < r.len() && lean_ws(r[at]) {
                at += 1;
                m += 1;
            }
            if m < k {
                return Err(format!(
                    "{k} whitespace characters of the leaves against {m} of the region at {at}"
                ));
            }
        } else {
            let before = at;
            while at < r.len() && lean_ws(r[at]) {
                at += 1;
            }
            if begins[i]
                && i > 0
                && at == before
                && l[i - 1].is_alphanumeric()
                && l[i].is_alphanumeric()
            {
                return Err(format!("two leaves meet inside a word at {at}"));
            }
            if r.get(at) != Some(&l[i]) {
                return Err(format!("the leaves leave the region at {at}"));
            }
            at += 1;
            i += 1;
        }
    }
    if r[at..].iter().all(|c| lean_ws(*c)) {
        Ok(())
    } else {
        Err("text of the region after the last leaf".to_owned())
    }
}

/// The leaves of a tree with the way each is read (R2, R2a, R2b).
pub fn flatten(stx: &Syntax) -> Vec<Item> {
    flatten_with(stx, &RawKinds::default())
}

/// [`flatten`], with the leaves of R2d read by text ([`RawKinds`]).
pub fn flatten_with(stx: &Syntax, raw_kinds: &RawKinds) -> Vec<Item> {
    let mut out = Vec::new();
    flatten_into(stx, How::Token, raw_kinds, &mut out);
    out
}

/// Counts of one or many read-backs.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Trees read back.
    pub trees: usize,
    /// Leaves seen (alternatives of choice nodes included).
    pub leaves: usize,
    /// Leaves read by the token reader (R3 included).
    pub by_token: usize,
    /// Of those, read by `fieldIdxFn` or `rawIdentFn` (R3).
    pub after_dot: usize,
    /// `versoCommentBody` regions (R2a) and the leaves they hold.
    pub verso_bodies: usize,
    pub verso_leaves: usize,
    /// Leaves matched by text (R2).
    pub by_text: usize,
    /// Of those, below a node of a raw kind (R2d).
    pub raw_text: usize,
    /// Leaves without width (R1).
    pub zero_width: usize,
    /// Choice nodes (R4).
    pub choices: usize,
    /// Parse-error commands whose reading stopped where Lean's did (R5a).
    pub stopped_at_error: usize,
    /// Leaves after a `<missing>` that did not read back (R5), not gated.
    pub after_missing: usize,
    /// Everything else that did not read back: defects.
    pub failures: Vec<String>,
}

impl Report {
    /// Adds another report.
    pub fn add(&mut self, other: Report) {
        self.trees += other.trees;
        self.leaves += other.leaves;
        self.by_token += other.by_token;
        self.after_dot += other.after_dot;
        self.by_text += other.by_text;
        self.raw_text += other.raw_text;
        self.verso_bodies += other.verso_bodies;
        self.verso_leaves += other.verso_leaves;
        self.zero_width += other.zero_width;
        self.choices += other.choices;
        self.stopped_at_error += other.stopped_at_error;
        self.after_missing += other.after_missing;
        self.failures.extend(other.failures);
    }
}

#[derive(Clone, Copy, Debug)]
struct Cursor {
    /// Where the next token starts (after trivia).
    pos: usize,
    /// Where the previous leaf ended.
    prev_end: usize,
    /// Whether the previous leaf was the atom `.`.
    prev_dot: bool,
    /// Whether a `<missing>` was passed (R5).
    after_missing: bool,
}

/// A source text with a token table, to read leaves from.
pub struct Source<'a> {
    text: &'a str,
    /// The parse-error message of the command being read (R5a).
    parse_error: Option<String>,
    input: InputContext,
    module: ParserModuleContext,
    tokens: TokenTable,
    raw_kinds: RawKinds,
}

/// The token table of a set of tokens.
pub fn token_table(tokens: &BTreeSet<String>) -> TokenTable {
    let mut table = TokenTable::new();
    for t in tokens {
        table.insert(t);
    }
    table
}

fn whitespace_fn() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| whitespace(c, s))
}

impl<'a> Source<'a> {
    /// `text` (the whole file or the probe input) read with `tokens`; `file_name` as Lean saw it.
    pub fn new(text: &'a str, file_name: &str, tokens: TokenTable) -> Source<'a> {
        Source {
            text,
            parse_error: None,
            input: InputContext::new(text, file_name),
            module: ParserModuleContext::new(Arc::new(EmptyEnv)),
            tokens,
            raw_kinds: RawKinds::default(),
        }
    }

    /// The node kinds whose leaves are read by text (R2d).
    pub fn set_raw_kinds(&mut self, raw_kinds: RawKinds) {
        self.raw_kinds = raw_kinds;
    }

    /// Reads with another token table from now on (the text and its file map are kept, so a
    /// pass over many commands of one file builds them once).
    pub fn set_tokens(&mut self, tokens: TokenTable) {
        self.tokens = tokens;
    }

    fn run(&self, p: &ParserFn, pos: usize) -> ParserState {
        let mut s = ParserState::new(self.text, BytePos::new(pos));
        run_parser_fn(
            p,
            self.input.clone(),
            self.module.clone(),
            self.tokens.clone(),
            &mut s,
        );
        s
    }

    /// The position after the trivia at `pos` (`pos` itself if reading them fails).
    pub fn after_trivia(&self, pos: usize) -> usize {
        let s = self.run(&whitespace_fn(), pos);
        if s.has_error() {
            pos
        } else {
            s.pos.byte_idx()
        }
    }

    /// Reads one token at `pos` with the reader of rule R3 or the token function: its text, its
    /// start, its end and the position after its trailing trivia.
    fn read_token(
        &self,
        pos: usize,
        after_dot: bool,
    ) -> Result<(String, usize, usize, usize, bool), String> {
        let c = self.text[pos..].chars().next().ok_or("end of input")?;
        let (p, special): (ParserFn, bool) = if after_dot && is_digit(c) {
            (Arc::new(field_idx_fn), true)
        } else if after_dot && (is_id_first(c) || is_id_begin_escape(c)) {
            (
                Arc::new(|c: &ParserContext, s: &mut ParserState| raw_ident_fn(true, c, s)),
                true,
            )
        } else {
            (
                Arc::new(|c: &ParserContext, s: &mut ParserState| token_fn(&[], c, s)),
                false,
            )
        };
        let s = self.run(&p, pos);
        if s.has_error() {
            return Err(format!("{:?}", s.error_msg));
        }
        let stx = s.stx_stack.back().cloned().ok_or("empty stack")?;
        let text = leaf_text(&stx).ok_or_else(|| format!("not a token: {stx:?}"))?;
        let start = stx.get_pos(false).map_or(pos, BytePos::byte_idx);
        let end = stx.get_tail_pos(false).map_or(pos, BytePos::byte_idx);
        Ok((text, start, end, s.pos.byte_idx(), special))
    }

    fn items(&self, items: &[Item], cur: &mut Cursor, ctx: &str, rep: &mut Report) {
        for (n, item) in items.iter().enumerate() {
            match item {
                Item::Missing => cur.after_missing = true,
                Item::Verso(leaves) => {
                    rep.leaves += leaves.len();
                    rep.verso_leaves += leaves.len();
                    rep.verso_bodies += 1;
                    // The closer belongs to the body when the module docs are Verso (`moduleDoc`),
                    // to the doc comment node otherwise (`docCommentCloseFn`).
                    let closed = leaves.last().is_some_and(|l| l == "-/");
                    let end = comment_block_end(self.text, cur.prev_end).map(|c| {
                        if closed {
                            c + 2
                        } else {
                            c
                        }
                    });
                    let checked =
                        end.map(|e| (e, verso_region_matches(leaves, &self.text[cur.prev_end..e])));
                    match checked {
                        Some((end, Ok(()))) => {
                            cur.prev_end = end;
                            cur.pos = if closed { self.after_trivia(end) } else { end };
                            cur.prev_dot = false;
                        }
                        other => {
                            fail(
                                rep,
                                cur,
                                format!(
                                    "{ctx}: Verso body at {} ({other:?}) does not hold {leaves:?}",
                                    cur.prev_end
                                ),
                            );
                            return;
                        }
                    }
                }
                Item::Choice(alts) => {
                    rep.choices += 1;
                    let mut ends = Vec::new();
                    let mut first = None;
                    for alt in alts {
                        let mut c2 = *cur;
                        self.items(alt, &mut c2, ctx, rep);
                        ends.push((c2.pos, c2.prev_end));
                        first.get_or_insert(c2);
                    }
                    if ends.windows(2).any(|w| w[0] != w[1]) {
                        fail(
                            rep,
                            cur,
                            format!("{ctx}: choice alternatives end at {ends:?}"),
                        );
                    }
                    if let Some(c2) = first {
                        *cur = c2;
                    }
                }
                Item::Leaf { text, how } => {
                    rep.leaves += 1;
                    if text.is_empty() {
                        rep.zero_width += 1;
                        continue;
                    }
                    if *how != How::Token && *how != How::FieldIdx {
                        let rest = &self.text[cur.prev_end..];
                        // Lean's `Char.isWhitespace`.
                        let trimmed = rest.trim_start_matches([' ', '\t', '\r', '\n']);
                        let after_ws = cur.prev_end + (rest.len() - trimmed.len());
                        let candidates: &[usize] = match how {
                            How::CommentBody => &[cur.prev_end, after_ws],
                            How::InterpolatedPiece | How::RawText => &[cur.prev_end, cur.pos],
                            How::RawCh | How::Token | How::FieldIdx => &[cur.prev_end],
                        };
                        let at = candidates
                            .iter()
                            .copied()
                            .find(|&at| self.text[at..].starts_with(text.as_str()));
                        match at {
                            // A leaf the opaque function built ends where its text ends: when that
                            // text ends with whitespace, the function read the whole run (byte
                            // for byte, no more whitespace follows).
                            Some(start)
                                if *how == How::RawText
                                    && text.ends_with([' ', '\t', '\r', '\n'])
                                    && self.text[start + text.len()..]
                                        .starts_with([' ', '\t', '\r', '\n']) =>
                            {
                                fail(rep, cur, format!(
                                        "{ctx}: leaf {n} {text:?} (RawText) at {start} is followed by more whitespace"
                                    ),
                                );
                                cur.prev_end = start + text.len();
                                cur.pos = self.after_trivia(cur.prev_end);
                                cur.prev_dot = false;
                            }
                            Some(start) => {
                                rep.by_text += 1;
                                if *how == How::RawText {
                                    rep.raw_text += 1;
                                }
                                cur.prev_end = start + text.len();
                                cur.pos = self.after_trivia(cur.prev_end);
                                cur.prev_dot = false;
                            }
                            None => {
                                let found: String = self.text[cur.pos..].chars().take(40).collect();
                                fail(
                                    rep,
                                    cur,
                                    format!(
                                        "{ctx}: leaf {n} {text:?} ({how:?}) not at {}: {found:?}",
                                        cur.pos
                                    ),
                                );
                                if !self.resync(text, cur) {
                                    return;
                                }
                            }
                        }
                        continue;
                    }
                    let after_dot =
                        *how == How::FieldIdx || (cur.prev_dot && cur.pos == cur.prev_end);
                    match self.read_token(cur.pos, after_dot) {
                        Ok((t, start, end, stop, special)) if t == *text && start == cur.pos => {
                            rep.by_token += 1;
                            if special {
                                rep.after_dot += 1;
                            }
                            cur.prev_end = end;
                            cur.pos = stop;
                            cur.prev_dot = text == ".";
                        }
                        Err(e)
                            if !cur.after_missing
                                && self.parse_error.as_deref().is_some_and(|m| e.contains(m))
                                && self.text[cur.pos..].starts_with(text.as_str()) =>
                        {
                            rep.stopped_at_error += 1;
                            cur.after_missing = true;
                        }
                        other => {
                            fail(
                                rep,
                                cur,
                                format!("{ctx}: leaf {n} {text:?} at {}: read {other:?}", cur.pos),
                            );
                            if !self.resync(text, cur) {
                                return;
                            }
                        }
                    }
                }
            }
        }
    }

    /// After a mismatch: continue after the leaf's text if it stands at the cursor.
    fn resync(&self, text: &str, cur: &mut Cursor) -> bool {
        for at in [cur.prev_end, cur.pos] {
            if self.text[at..].starts_with(text) {
                cur.prev_end = at + text.len();
                cur.pos = self.after_trivia(cur.prev_end);
                cur.prev_dot = text == ".";
                return true;
            }
        }
        false
    }

    /// Reads the leaves of a command tree over `range` (rules R1-R5).
    /// `parse_error` is the message of Lean's parse error in the command, if there is one.
    pub fn read_command(
        &mut self,
        tree: &Syntax,
        range: [usize; 2],
        parse_error: Option<&str>,
        ctx: &str,
    ) -> Report {
        self.parse_error = parse_error.map(str::to_owned);
        let mut rep = Report {
            trees: 1,
            ..Report::default()
        };
        let mut cur = Cursor {
            pos: range[0],
            prev_end: range[0],
            prev_dot: false,
            after_missing: false,
        };
        self.items(
            &flatten_with(tree, &self.raw_kinds),
            &mut cur,
            ctx,
            &mut rep,
        );
        if parse_error.is_none() && !cur.after_missing && cur.prev_end != range[1] {
            fail(
                &mut rep,
                &cur,
                format!(
                    "{ctx}: last leaf ends at {}, the command at {}",
                    cur.prev_end, range[1]
                ),
            );
        }
        rep
    }

    /// Reads the leaves of a probe tree: Lean's leading `whitespace`, then the leaves; at the end
    /// the whole input must have been read. R2d applies as for a command (W9: the class-C probes
    /// of Mathlib's cross-reference tags; the repository's fixtures have no raw kinds).
    pub fn read_probe(&self, tree: &Syntax, ctx: &str) -> Report {
        let mut rep = Report {
            trees: 1,
            ..Report::default()
        };
        let start = self.after_trivia(0);
        let mut cur = Cursor {
            pos: start,
            prev_end: start,
            prev_dot: false,
            after_missing: false,
        };
        self.items(
            &flatten_with(tree, &self.raw_kinds),
            &mut cur,
            ctx,
            &mut rep,
        );
        if !cur.after_missing && cur.pos != self.text.len() {
            fail(
                &mut rep,
                &cur,
                format!("{ctx}: reading stops at {} of {}", cur.pos, self.text.len()),
            );
        }
        rep
    }
}

fn fail(rep: &mut Report, cur: &Cursor, msg: String) {
    if cur.after_missing {
        rep.after_missing += 1;
    } else {
        rep.failures.push(msg);
    }
}

/// The text of a token as the reader built it: an atom's value, an identifier's raw text, the
/// atom of a literal node.
pub fn leaf_text(stx: &Syntax) -> Option<String> {
    match stx {
        Syntax::Atom(a) => Some(a.val.to_string()),
        Syntax::Ident(i) => Some(i.raw_val.to_string()),
        Syntax::Node(n) => match n.args.as_slice() {
            [Syntax::Atom(a)] => Some(a.val.to_string()),
            _ => None,
        },
        Syntax::Missing => None,
    }
}

/// Reads a canonical tree (the reader of `canon`).
pub fn tree(text: &str) -> Syntax {
    read_tree(text)
        .unwrap_or_else(|e| panic!("canon cannot read {text:?}: {e}"))
        .syntax
}
