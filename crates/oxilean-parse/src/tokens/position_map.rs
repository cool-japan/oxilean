//! The position mapper: one conversion between the three ways OxiLean counts positions in a
//! source text.
//!
//! - **Character offsets** (Unicode scalar values from the start of the text): the unit of
//!   [`Span::start`] / [`Span::end`], because the lexer reads the source as `char`s.
//! - **UTF-8 byte offsets**: the unit of [`ByteRange`], of the info tree queries and of Lean's own
//!   `String.Pos` (the infoview oracle records use it).
//! - **LSP positions**: a 0-based line and a column counted in UTF-16 code units
//!   ([`LspPosition`]), the unit of the Language Server Protocol.
//!
//! A [`PositionMap`] is built once per text (one pass) and answers every conversion in
//! `O(log lines + line length)`.
//!
//! # Line and column rules
//!
//! They are Lean's (`Lean.FileMap.ofString`, `Lean.FileMap.lspPosToUtf8Pos` and
//! `Lean.FileMap.utf8PosToLspPos` in Lean 4.37): a line ends at `'\n'` and only there. A `'\r'`
//! before the `'\n'` of a CRLF line is an ordinary character of that line and has a column of its
//! own. The `'\n'` itself is the last position of its line. A character outside the Basic
//! Multilingual Plane (an emoji, `𝔸`) is two UTF-16 code units wide.
//!
//! Positions that do not name a character boundary are resolved the way an editor expects:
//! - a byte offset inside a multi-byte character rounds down to the start of that character;
//! - an LSP column inside a surrogate pair rounds up to the end of the character (as Lean does);
//! - an LSP column past the end of its line is the end of the line (the LSP specification: "If
//!   the character value is greater than the line length it defaults back to the line length");
//! - a line past the last line, and any offset past the end, is the end of the text.

use super::Span;
use crate::tactic_parser::faults::{self, Fault};
use crate::tactic_parser::ByteRange;

/// A position as the Language Server Protocol counts it: a 0-based line and a 0-based column in
/// UTF-16 code units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LspPosition {
    /// 0-based line.
    pub line: u32,
    /// 0-based column in UTF-16 code units.
    pub character: u32,
}

impl LspPosition {
    /// A position from its line and column.
    pub fn new(line: u32, character: u32) -> Self {
        Self { line, character }
    }
}

/// A half-open range between two [`LspPosition`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LspRange {
    /// First position of the range.
    pub start: LspPosition,
    /// Position one past the end of the range.
    pub end: LspPosition,
}

impl LspRange {
    /// A range from its two ends.
    pub fn new(start: LspPosition, end: LspPosition) -> Self {
        Self { start, end }
    }
}

/// The start of one line of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineStart {
    /// Byte offset of the first character of the line.
    byte: usize,
    /// Character offset of the first character of the line.
    char: usize,
    /// Whether every character of the line is ASCII (then bytes, characters and UTF-16 units of
    /// the line coincide and no walk is needed).
    ascii: bool,
}

/// The position mapper of one source text. See the [module documentation](self) for the rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositionMap {
    text: String,
    /// One entry per line, in order; the first line starts at offset 0. A text that ends with
    /// `'\n'` has an empty last line after it.
    lines: Vec<LineStart>,
    /// Number of characters of the text.
    char_len: usize,
}

/// The width of `c` in UTF-16 code units.
fn utf16_width(c: char) -> usize {
    if faults::active(Fault::Utf8AsUtf16) {
        c.len_utf8()
    } else {
        c.len_utf16()
    }
}

/// The length of `text` in UTF-16 code units: the LSP column of the position after `text` when
/// `text` is the start of a line.
///
/// This and [`utf16_column_to_byte`] are the column rules of [`PositionMap`], for code that keeps
/// its own line table (an editor buffer); everything else should use a [`PositionMap`].
pub fn utf16_len(text: &str) -> usize {
    text.chars().map(utf16_width).sum()
}

/// The byte offset into `line` (one line, without its `'\n'`) of the LSP column `character`:
/// a column inside a surrogate pair rounds up to the end of its character, a column past the end
/// is the end of the line (see the [module documentation](self)).
pub fn utf16_column_to_byte(line: &str, character: usize) -> usize {
    let mut units = 0usize;
    for (b, c) in line.char_indices() {
        if units >= character {
            return b;
        }
        units += utf16_width(c);
    }
    line.len()
}

impl PositionMap {
    /// Builds the mapper of `text` (one pass over it).
    pub fn new(text: &str) -> Self {
        let mut lines = Vec::new();
        let mut line_start = LineStart {
            byte: 0,
            char: 0,
            ascii: true,
        };
        let mut chars = 0usize;
        for (byte, c) in text.char_indices() {
            chars += 1;
            if !c.is_ascii() {
                line_start.ascii = false;
            }
            if c == '\n' {
                lines.push(line_start);
                line_start = LineStart {
                    byte: byte + 1,
                    char: chars,
                    ascii: true,
                };
            }
        }
        lines.push(line_start);
        Self {
            text: text.to_string(),
            lines,
            char_len: chars,
        }
    }

    /// The text this mapper was built from.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Length of the text in bytes.
    pub fn len_bytes(&self) -> usize {
        self.text.len()
    }

    /// Length of the text in characters.
    pub fn len_chars(&self) -> usize {
        self.char_len
    }

    /// Number of lines (at least 1; a text ending in `'\n'` has an empty last line).
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Byte offset of the start of 0-based `line`, or `None` past the last line.
    pub fn line_start_byte(&self, line: usize) -> Option<usize> {
        self.lines.get(line).map(|l| l.byte)
    }

    /// Byte offset of the end of 0-based `line`: its `'\n'`, or the end of the text for the last
    /// line. `None` past the last line.
    pub fn line_end_byte(&self, line: usize) -> Option<usize> {
        if line >= self.lines.len() {
            return None;
        }
        Some(match self.lines.get(line + 1) {
            Some(next) => next.byte - 1,
            None => self.text.len(),
        })
    }

    /// The text of 0-based `line` without its `'\n'`, or `None` past the last line.
    pub fn line_text(&self, line: usize) -> Option<&str> {
        let start = self.line_start_byte(line)?;
        let end = self.line_end_byte(line)?;
        self.text.get(start..end)
    }

    /// The largest character boundary at or before `byte` (the end of the text past it).
    pub fn floor_char_boundary(&self, byte: usize) -> usize {
        if byte >= self.text.len() {
            return self.text.len();
        }
        let mut b = byte;
        while !self.text.is_char_boundary(b) {
            b -= 1;
        }
        b
    }

    /// 0-based line of the byte offset `byte` (clamped to the text).
    pub fn line_of_byte(&self, byte: usize) -> usize {
        let byte = byte.min(self.text.len());
        match self.lines.binary_search_by(|l| l.byte.cmp(&byte)) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
    }

    /// 0-based line of the character offset `char_offset` (clamped to the text).
    pub fn line_of_char(&self, char_offset: usize) -> usize {
        let c = char_offset.min(self.char_len);
        match self.lines.binary_search_by(|l| l.char.cmp(&c)) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
    }

    /// Byte offset of the character offset `char_offset` (the end of the text past it).
    pub fn char_to_byte(&self, char_offset: usize) -> usize {
        if char_offset >= self.char_len {
            return self.text.len();
        }
        let line = self.lines[self.line_of_char(char_offset)];
        let within = char_offset - line.char;
        if line.ascii {
            return line.byte + within;
        }
        match self.text[line.byte..].char_indices().nth(within) {
            Some((b, _)) => line.byte + b,
            None => self.text.len(),
        }
    }

    /// Character offset of the byte offset `byte` (rounded down to a character boundary; the
    /// number of characters past the end).
    pub fn byte_to_char(&self, byte: usize) -> usize {
        let byte = self.floor_char_boundary(byte);
        let line = self.lines[self.line_of_byte(byte)];
        if line.ascii {
            return line.char + (byte - line.byte);
        }
        line.char + self.text[line.byte..byte].chars().count()
    }

    /// LSP position of the byte offset `byte` (rounded down to a character boundary).
    pub fn byte_to_lsp(&self, byte: usize) -> LspPosition {
        let byte = self.floor_char_boundary(byte);
        let line_index = self.line_of_byte(byte);
        let line = self.lines[line_index];
        let column = if line.ascii {
            byte - line.byte
        } else {
            utf16_len(&self.text[line.byte..byte])
        };
        LspPosition::new(to_u32(line_index), to_u32(column))
    }

    /// Byte offset of the LSP position `pos` (see the module documentation for positions that
    /// are not a character boundary or lie past a line or the text).
    pub fn lsp_to_byte(&self, pos: LspPosition) -> usize {
        let line_index = pos.line as usize;
        let (Some(start), Some(end)) = (
            self.line_start_byte(line_index),
            self.line_end_byte(line_index),
        ) else {
            return self.text.len();
        };
        let target = pos.character as usize;
        if self.lines[line_index].ascii {
            return start + target.min(end - start);
        }
        start + utf16_column_to_byte(&self.text[start..end], target)
    }

    /// LSP position of the character offset `char_offset`.
    pub fn char_to_lsp(&self, char_offset: usize) -> LspPosition {
        self.byte_to_lsp(self.char_to_byte(char_offset))
    }

    /// Character offset of the LSP position `pos`.
    pub fn lsp_to_char(&self, pos: LspPosition) -> usize {
        self.byte_to_char(self.lsp_to_byte(pos))
    }

    /// Lean's `Position` of the byte offset `byte`: a 1-based line and a 0-based column counted
    /// in characters (code points).
    pub fn byte_to_lean_position(&self, byte: usize) -> (usize, usize) {
        let byte = self.floor_char_boundary(byte);
        let line_index = self.line_of_byte(byte);
        let line = self.lines[line_index];
        (line_index + 1, self.byte_to_char(byte) - line.char)
    }

    /// The byte range of a [`Span`] (whose offsets count characters).
    pub fn span_to_bytes(&self, span: &Span) -> ByteRange {
        let start = self.char_to_byte(span.start);
        let end = self.char_to_byte(span.end.max(span.start));
        ByteRange { start, end }
    }

    /// The LSP range of a [`Span`].
    pub fn span_to_lsp(&self, span: &Span) -> LspRange {
        self.bytes_to_lsp(self.span_to_bytes(span))
    }

    /// The LSP range of a byte range.
    pub fn bytes_to_lsp(&self, range: ByteRange) -> LspRange {
        LspRange::new(self.byte_to_lsp(range.start), self.byte_to_lsp(range.end))
    }

    /// The byte range of an LSP range.
    pub fn lsp_to_bytes(&self, range: LspRange) -> ByteRange {
        ByteRange {
            start: self.lsp_to_byte(range.start),
            end: self.lsp_to_byte(range.end),
        }
    }

    /// The [`Span`] (character offsets, 1-based line and character column of its start) of a
    /// byte range.
    pub fn bytes_to_span(&self, range: ByteRange) -> Span {
        let start = self.byte_to_char(range.start);
        let end = self.byte_to_char(range.end.max(range.start));
        let (line, column) = self.byte_to_lean_position(range.start);
        Span::new(start, end, line, column + 1)
    }
}

/// `n` as a `u32`, saturating (an LSP position cannot express more).
fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
