//! Positions in a source text: lines, columns and offsets (`Lean.FileMap`,
//! `Lean/Data/Position.lean`).
//!
//! A [`FileMap`] is built once per source text. It converts the UTF-8 byte offsets used
//! everywhere in this crate ([`BytePos`]) to and from
//!
//! * Lean's [`Position`]: a **1-based line** and a **0-based column counted in code points**
//!   (this is what Lean prints in messages, `file:line:column`), and
//! * code-point offsets from the start of the text (what `crates/oxilean-parse` and some dumps
//!   use).
//!
//! The first three conversions ([`FileMap::to_position`], [`FileMap::of_position`],
//! [`FileMap::line_start`]) are ports of Lean's functions with their exact behaviour at the
//! edges; they are replayed against real Lean in `tests/filemap_lean.rs`. Lean's conversion to
//! UTF-16 columns for the language server (`FileMap.utf8PosToLspPos`) is not ported here.

use crate::syntax::BytePos;
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// `Lean.Position`: a line (1-based) and a column (0-based, in code points).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Position {
    /// The line, starting at 1.
    pub line: usize,
    /// The column: the number of code points between the start of the line and the position.
    pub column: usize,
}

/// `Lean.FileMap`: a source text with the positions of its line starts.
#[derive(Clone, Debug)]
pub struct FileMap {
    source: Arc<str>,
    /// Lean's `positions`: `0`, then the position after every `\n`, then the end of the text.
    /// It always has at least two entries; when the text ends in `\n` the end appears twice.
    positions: Vec<BytePos>,
    /// For every entry of `positions`, the number of code points before it.
    char_offsets: Vec<usize>,
}

impl FileMap {
    /// `FileMap.ofString`: the map of `source`.
    pub fn of_string(source: &str) -> FileMap {
        FileMap::new(Arc::from(source))
    }

    /// The map of a shared source text.
    pub fn new(source: Arc<str>) -> FileMap {
        let mut positions = vec![BytePos::ZERO];
        let mut char_offsets = vec![0];
        let mut chars = 0;
        for (offset, c) in source.char_indices() {
            chars += 1;
            if c == '\n' {
                positions.push(BytePos::new(offset + 1));
                char_offsets.push(chars);
            }
        }
        positions.push(BytePos::new(source.len()));
        char_offsets.push(chars);
        FileMap {
            source,
            positions,
            char_offsets,
        }
    }

    /// The source text (`FileMap.source`).
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The shared source text.
    pub fn source_arc(&self) -> &Arc<str> {
        &self.source
    }

    /// `FileMap.positions`: `0`, the position after every newline, and the end of the text.
    pub fn positions(&self) -> &[BytePos] {
        &self.positions
    }

    /// `FileMap.getLastLine`: `positions.size - 1`.
    pub fn get_last_line(&self) -> usize {
        self.positions.len() - 1
    }

    /// `FileMap.getLine x`: `min (x + 1) getLastLine`.
    fn get_line(&self, index: usize) -> usize {
        (index + 1).min(self.get_last_line())
    }

    /// The index `b` of the line that `toPosition` assigns to `pos` (its binary search), or
    /// `Err(m)` when `pos` is exactly the entry `m` the search probed.
    fn search(&self, pos: BytePos) -> Result<usize, usize> {
        let (mut b, mut e) = (0, self.positions.len() - 1);
        loop {
            if e == b + 1 {
                return Ok(b);
            }
            let m = (b + e) / 2;
            let pos_m = self.positions[m];
            if pos == pos_m {
                return Err(m);
            }
            if pos > pos_m {
                b = m;
            } else {
                e = m;
            }
        }
    }

    /// The number of code points from `line_start` to `pos`: Lean's `toColumn`.
    ///
    /// Lean walks character by character until it stands on `pos` or at the end of the text.
    /// Hence a `pos` inside a character is never met and the walk runs **to the end of the
    /// text**; this is reproduced.
    fn to_column(&self, line_start: BytePos, pos: BytePos) -> usize {
        let tail = &self.source[line_start.byte_idx()..];
        let mut column = 0;
        for (offset, _) in tail.char_indices() {
            if line_start.byte_idx() + offset == pos.byte_idx() {
                return column;
            }
            column += 1;
        }
        column
    }

    /// `FileMap.toPosition`: line and column of a byte position.
    ///
    /// * The position at the very start of a line is column 0 of that line; the end of a text
    ///   that ends in a newline is column 0 of the line after the last one.
    /// * A position past the end of the text is on the last line, with the **byte** distance
    ///   from the end as its column (Lean uses this for errors at the end of input).
    /// * A position inside a multi-byte character gets the column of the end of the text (see
    ///   the note on the column walk above; Lean never produces such positions).
    pub fn to_position(&self, pos: BytePos) -> Position {
        let last = self.positions[self.positions.len() - 1];
        if pos > last {
            return Position {
                line: self.get_last_line(),
                column: last.byte_distance(pos),
            };
        }
        match self.search(pos) {
            Ok(b) => Position {
                line: self.get_line(b),
                column: self.to_column(self.positions[b], pos),
            },
            Err(m) => Position {
                line: self.get_line(m),
                column: 0,
            },
        }
    }

    /// `FileMap.lineStart line`: the position where the (1-based) line starts. Line 0 is treated
    /// as line 1 (subtraction of naturals); a line past the last one gives the end of the text.
    pub fn line_start(&self, line: usize) -> BytePos {
        match self.positions.get(line.saturating_sub(1)) {
            Some(pos) => *pos,
            None => self.positions[self.positions.len() - 1],
        }
    }

    /// `FileMap.ofPosition`: the byte position of a line and column: `column` code points after
    /// the start of the line. The walk does not stop at the end of the line (a column past the
    /// end of the line lands in the following lines) and stops at the end of the text.
    pub fn of_position(&self, position: Position) -> BytePos {
        let start = self.line_start(position.line).byte_idx();
        let tail = &self.source[start..];
        match tail.char_indices().nth(position.column) {
            Some((offset, _)) => BytePos::new(start + offset),
            None => BytePos::new(self.source.len()),
        }
    }

    /// The number of code points before `pos`: the code-point offset of a byte position.
    ///
    /// `pos` is clipped to the text; a position inside a character counts that character as not
    /// yet passed.
    pub fn char_offset(&self, pos: BytePos) -> usize {
        let byte_idx = pos.byte_idx().min(self.source.len());
        // The last line start that is not after the position.
        let line = self
            .positions
            .partition_point(|p| p.byte_idx() <= byte_idx)
            .saturating_sub(1);
        let start = self.positions[line].byte_idx();
        let within = self.source[start..]
            .char_indices()
            .take_while(|(offset, c)| start + offset + c.len_utf8() <= byte_idx)
            .count();
        self.char_offsets[line] + within
    }

    /// The byte position of the code point with offset `char_offset` (the inverse of
    /// [`FileMap::char_offset`] on character boundaries); the end of the text when the offset is
    /// past it.
    pub fn byte_pos_of_char_offset(&self, char_offset: usize) -> BytePos {
        let line = self
            .char_offsets
            .partition_point(|c| *c <= char_offset)
            .saturating_sub(1);
        let start = self.positions[line].byte_idx();
        let within = char_offset - self.char_offsets[line];
        match self.source[start..].char_indices().nth(within) {
            Some((offset, _)) => BytePos::new(start + offset),
            None => BytePos::new(self.source.len()),
        }
    }

    /// The total number of code points of the text.
    pub fn char_len(&self) -> usize {
        self.char_offsets[self.char_offsets.len() - 1]
    }
}
