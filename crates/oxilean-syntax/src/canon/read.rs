//! The reader: canonical tree text to [`Syntax`], with structured names.
//!
//! # Grammar
//!
//! ```text
//! tree  := node | null | atom | ident | "<missing>"
//! node  := "(" KIND (" " tree)* ")"         KIND in Name.toString form, never `null`
//! null  := "[" (tree (" " tree)*)? "]"
//! atom  := '"' (char other than \ and "  |  "\\"  |  "\"")* '"'
//! ident := NAME-TEXT                         raw source text of the identifier
//! ```
//!
//! No other whitespace occurs; children are separated by exactly one space. `KIND` and an
//! identifier are *name texts*: a maximal run of escaped parts `«…»` (which may contain spaces,
//! brackets and quotes) and characters other than space, `(`, `)`, `[`, `]`, `"` and `«`.
//!
//! # The empty identifier
//!
//! The identifier of a `hygieneInfo` node has empty raw text (`hygieneInfoFn`,
//! `Lean/Parser/Basic.lean`: `mkIdent info str .anonymous` with an empty substring `str`), so the
//! printer writes `toString .anonymous` = `[anonymous]` for it (`identText`). The same text is a
//! null node holding the identifier `anonymous`. The reader therefore reads `[anonymous]` as the
//! empty identifier (raw text empty, value anonymous) **when it is a child of a node of kind
//! `hygieneInfo`** (`hygieneInfoKind`), and as a null node everywhere else. In the gold dump this
//! rule decides every case (see `tests/canon_gold.rs`).
//!
//! # What the text does not hold
//!
//! Source information is not part of the text: every tree read has [`SourceInfo::None`]
//! everywhere, and preresolved names of identifiers are empty. Atoms that a parser made up
//! (the synthetic `(num "2")` of Mathlib's subscript parser for the source text `₂`) are ordinary
//! atoms here; only a comparison with the source text can tell them apart.
//!
//! # Doubtful names
//!
//! Every kind and every identifier goes through a [`NameSource`]. A name whose text does not
//! determine it ([`NameDoubt`]) is recorded in [`ReadTree::doubts`] together with its byte
//! offset; [`read_tree_strict`] refuses such a text instead.

use super::names::{KindReading, LeanNames, NameDoubt, NameSource};
use crate::name::{Name, NameError, ID_BEGIN_ESCAPE, ID_END_ESCAPE};
use crate::syntax::{kinds, SourceInfo, Syntax};
use std::collections::HashMap;
use std::fmt;

/// What is wrong with a text that is not a canonical tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanonErrorKind {
    /// The text ends inside a tree.
    UnexpectedEnd,
    /// A character that cannot start or continue a tree here.
    UnexpectedChar(char),
    /// Text after the complete tree.
    TrailingText,
    /// An atom without its closing `"`.
    UnterminatedAtom,
    /// A backslash in an atom that is not followed by `\` or `"`.
    BadAtomEscape,
    /// A `«` without a closing `»` in a kind or identifier.
    UnterminatedEscape,
    /// `(` not followed by a kind.
    MissingKind,
    /// A node written `(null …)`: the null kind is always written with brackets.
    NullKindInParens,
    /// A name that does not fit the name model.
    Name(NameError),
    /// A name whose text does not determine it ([`read_tree_strict`] only).
    DoubtfulName(NameDoubt),
}

/// A text that is not a canonical tree: what and where (byte offset).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanonError {
    /// The byte offset in the text.
    pub offset: usize,
    /// What is wrong.
    pub kind: CanonErrorKind,
}

impl fmt::Display for CanonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "canonical tree text, byte {}: ", self.offset)?;
        match &self.kind {
            CanonErrorKind::UnexpectedEnd => f.write_str("unexpected end of text"),
            CanonErrorKind::UnexpectedChar(c) => write!(f, "unexpected character {c:?}"),
            CanonErrorKind::TrailingText => f.write_str("text after the tree"),
            CanonErrorKind::UnterminatedAtom => f.write_str("atom without closing quote"),
            CanonErrorKind::BadAtomEscape => {
                f.write_str("backslash in an atom not followed by a backslash or a quote")
            }
            CanonErrorKind::UnterminatedEscape => f.write_str("`«` without closing `»`"),
            CanonErrorKind::MissingKind => f.write_str("node without kind"),
            CanonErrorKind::NullKindInParens => {
                f.write_str("the null kind must be written with brackets")
            }
            CanonErrorKind::Name(error) => write!(f, "{error}"),
            CanonErrorKind::DoubtfulName(doubt) => write!(f, "doubtful name: {doubt}"),
        }
    }
}

impl std::error::Error for CanonError {}

/// A name in a text read whose text does not determine it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoubtfulName {
    /// Byte offset of the name text.
    pub offset: usize,
    /// The name text.
    pub text: String,
    /// `true` for a node kind, `false` for an identifier.
    pub is_kind: bool,
    /// Why the text does not determine the name.
    pub doubt: NameDoubt,
}

/// The result of reading a canonical tree.
#[derive(Clone, Debug)]
pub struct ReadTree {
    /// The tree.
    pub syntax: Syntax,
    /// The names whose text does not determine them, in text order.
    pub doubts: Vec<DoubtfulName>,
}

/// Reads a canonical tree with [`LeanNames`]; doubtful names are listed in the result.
pub fn read_tree(text: &str) -> Result<ReadTree, CanonError> {
    Reader::new(&LeanNames).read(text)
}

/// Reads a canonical tree with [`LeanNames`] and refuses a text with a doubtful name.
pub fn read_tree_strict(text: &str) -> Result<Syntax, CanonError> {
    let read = read_tree(text)?;
    match read.doubts.first() {
        Some(doubt) => Err(CanonError {
            offset: doubt.offset,
            kind: CanonErrorKind::DoubtfulName(doubt.doubt),
        }),
        None => Ok(read.syntax),
    }
}

/// One open node while reading.
struct Frame {
    /// `None` for a null node.
    kind: Option<Name>,
    args: Vec<Syntax>,
    /// The node is of kind `hygieneInfo`.
    hygiene: bool,
}

/// A reusable reader. It keeps the kinds it has read, so that one reader used for many trees
/// shares one [`Name`] per kind text.
pub struct Reader<'s> {
    names: &'s dyn NameSource,
    kinds: HashMap<Box<str>, KindReading>,
}

impl fmt::Debug for Reader<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reader")
            .field("kinds", &self.kinds.len())
            .finish_non_exhaustive()
    }
}

/// The characters that end a name text outside `«…»`.
fn ends_name_text(c: char) -> bool {
    matches!(c, ' ' | '(' | ')' | '[' | ']' | '"')
}

/// The text of the empty identifier: `toString Name.anonymous`.
const EMPTY_IDENT_TEXT: &str = "[anonymous]";
/// The text of `Syntax.missing`.
const MISSING_TEXT: &str = "<missing>";

/// What the reader expects next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// A tree.
    Item,
    /// The first child or the end of the node just opened.
    AfterOpen,
    /// Another child or the end of the innermost open node.
    AfterChild,
}

/// The result of reading one item.
enum Item {
    /// A complete tree.
    Leaf(Syntax),
    /// A node or null node was opened (a frame was pushed).
    Opened,
}

fn error(offset: usize, kind: CanonErrorKind) -> CanonError {
    CanonError { offset, kind }
}

/// Closes the innermost frame into a node.
fn close_frame(stack: &mut Vec<Frame>, pos: usize) -> Result<Syntax, CanonError> {
    let frame = stack
        .pop()
        .ok_or_else(|| error(pos, CanonErrorKind::UnexpectedEnd))?;
    let kind = frame.kind.unwrap_or_else(|| kinds::null().clone());
    Ok(Syntax::node(SourceInfo::None, kind, frame.args))
}

/// The root is complete at `pos`: nothing may follow it.
fn finish(
    text: &str,
    pos: usize,
    syntax: Syntax,
    doubts: Vec<DoubtfulName>,
) -> Result<ReadTree, CanonError> {
    if pos != text.len() {
        return Err(error(pos, CanonErrorKind::TrailingText));
    }
    Ok(ReadTree { syntax, doubts })
}

impl<'s> Reader<'s> {
    /// A reader that reads names with `names`.
    pub fn new(names: &'s dyn NameSource) -> Reader<'s> {
        Reader {
            names,
            kinds: HashMap::new(),
        }
    }

    /// Reads one canonical tree.
    pub fn read(&mut self, text: &str) -> Result<ReadTree, CanonError> {
        let mut doubts = Vec::new();
        let mut stack: Vec<Frame> = Vec::new();
        let mut pos = 0usize;
        let mut state = State::Item;
        loop {
            match state {
                State::Item => match self.read_item(text, &mut pos, &mut stack, &mut doubts)? {
                    Item::Opened => state = State::AfterOpen,
                    Item::Leaf(tree) => match stack.last_mut() {
                        Some(frame) => {
                            frame.args.push(tree);
                            state = State::AfterChild;
                        }
                        None => return finish(text, pos, tree, doubts),
                    },
                },
                State::AfterOpen | State::AfterChild => {
                    let Some(frame) = stack.last() else {
                        return Err(error(pos, CanonErrorKind::UnexpectedEnd));
                    };
                    let is_node = frame.kind.is_some();
                    let close = if is_node { ')' } else { ']' };
                    match text[pos..].chars().next() {
                        Some(c) if c == close => {
                            pos += 1;
                            let tree = close_frame(&mut stack, pos)?;
                            match stack.last_mut() {
                                Some(parent) => {
                                    parent.args.push(tree);
                                    state = State::AfterChild;
                                }
                                None => return finish(text, pos, tree, doubts),
                            }
                        }
                        // Children of a node and every child after the first one of a null
                        // node are preceded by one space; the first child of a null node is not.
                        Some(' ') if is_node || state == State::AfterChild => {
                            pos += 1;
                            state = State::Item;
                        }
                        Some(_) if !is_node && state == State::AfterOpen => state = State::Item,
                        Some(c) => return Err(error(pos, CanonErrorKind::UnexpectedChar(c))),
                        None => return Err(error(pos, CanonErrorKind::UnexpectedEnd)),
                    }
                }
            }
        }
    }

    /// Reads the item at `pos`: a complete leaf, or the head of a node or null node (then a
    /// frame is pushed).
    fn read_item(
        &mut self,
        text: &str,
        pos: &mut usize,
        stack: &mut Vec<Frame>,
        doubts: &mut Vec<DoubtfulName>,
    ) -> Result<Item, CanonError> {
        let start = *pos;
        let rest = &text[start..];
        let Some(first) = rest.chars().next() else {
            return Err(error(start, CanonErrorKind::UnexpectedEnd));
        };
        match first {
            '(' => {
                *pos += 1;
                let kind_text = name_text(text, pos)?;
                if kind_text.is_empty() {
                    return Err(error(start + 1, CanonErrorKind::MissingKind));
                }
                let reading = self.kind(kind_text, start + 1)?;
                if reading.name == *kinds::null() {
                    return Err(error(start + 1, CanonErrorKind::NullKindInParens));
                }
                if let Some(doubt) = reading.doubt {
                    doubts.push(DoubtfulName {
                        offset: start + 1,
                        text: kind_text.to_owned(),
                        is_kind: true,
                        doubt,
                    });
                }
                let hygiene = reading.name == *kinds::hygiene_info();
                stack.push(Frame {
                    kind: Some(reading.name),
                    args: Vec::new(),
                    hygiene,
                });
                Ok(Item::Opened)
            }
            '[' => {
                let in_hygiene = stack.last().is_some_and(|frame| frame.hygiene);
                if in_hygiene && rest.starts_with(EMPTY_IDENT_TEXT) {
                    *pos += EMPTY_IDENT_TEXT.len();
                    return Ok(Item::Leaf(Syntax::ident(
                        SourceInfo::None,
                        "",
                        Name::anonymous(),
                        Vec::new(),
                    )));
                }
                *pos += 1;
                stack.push(Frame {
                    kind: None,
                    args: Vec::new(),
                    hygiene: false,
                });
                Ok(Item::Opened)
            }
            '"' => read_atom(text, pos).map(Item::Leaf),
            '<' if rest.starts_with(MISSING_TEXT) => {
                *pos += MISSING_TEXT.len();
                Ok(Item::Leaf(Syntax::Missing))
            }
            c if ends_name_text(c) => Err(error(start, CanonErrorKind::UnexpectedChar(c))),
            _ => {
                let ident_text = name_text(text, pos)?;
                let reading = self
                    .names
                    .ident(ident_text)
                    .map_err(|e| error(start, CanonErrorKind::Name(e)))?;
                if let Some(doubt) = reading.doubt {
                    doubts.push(DoubtfulName {
                        offset: start,
                        text: ident_text.to_owned(),
                        is_kind: false,
                        doubt,
                    });
                }
                Ok(Item::Leaf(Syntax::ident(
                    SourceInfo::None,
                    &reading.raw,
                    reading.val,
                    Vec::new(),
                )))
            }
        }
    }

    /// Reads a kind text through the name source, once per distinct text.
    fn kind(&mut self, text: &str, offset: usize) -> Result<KindReading, CanonError> {
        if let Some(reading) = self.kinds.get(text) {
            return Ok(reading.clone());
        }
        let reading = self.names.kind(text).map_err(|e| CanonError {
            offset,
            kind: CanonErrorKind::Name(e),
        })?;
        self.kinds.insert(text.into(), reading.clone());
        Ok(reading)
    }
}

/// Reads a name text at `pos` (see the [module documentation](self)) and advances `pos`.
fn name_text<'t>(text: &'t str, pos: &mut usize) -> Result<&'t str, CanonError> {
    let start = *pos;
    let mut i = start;
    while let Some(c) = text[i..].chars().next() {
        if c == ID_BEGIN_ESCAPE {
            let body = i + c.len_utf8();
            match text[body..].find(ID_END_ESCAPE) {
                Some(end) => i = body + end + ID_END_ESCAPE.len_utf8(),
                None => {
                    return Err(CanonError {
                        offset: i,
                        kind: CanonErrorKind::UnterminatedEscape,
                    })
                }
            }
        } else if ends_name_text(c) {
            break;
        } else {
            i += c.len_utf8();
        }
    }
    *pos = i;
    Ok(&text[start..i])
}

/// Reads an atom at `pos` (which holds `"`).
fn read_atom(text: &str, pos: &mut usize) -> Result<Syntax, CanonError> {
    let start = *pos;
    let mut value = String::new();
    let mut chars = text[start + 1..].char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => {
                *pos = start + 1 + i + 1;
                return Ok(Syntax::atom(SourceInfo::None, &value));
            }
            '\\' => match chars.next() {
                Some((_, escaped @ ('\\' | '"'))) => value.push(escaped),
                _ => {
                    return Err(CanonError {
                        offset: start + 1 + i,
                        kind: CanonErrorKind::BadAtomEscape,
                    })
                }
            },
            other => value.push(other),
        }
    }
    Err(CanonError {
        offset: start,
        kind: CanonErrorKind::UnterminatedAtom,
    })
}
