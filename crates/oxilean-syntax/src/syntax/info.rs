//! Positions, spans and source information (`String.Pos.Raw`, `Substring.Raw`, `Lean.SourceInfo`,
//! `Lean.Syntax.Range`).

use super::Syntax;

/// A position in a source text: a **UTF-8 byte offset** (`String.Pos.Raw`, field `byteIdx`).
///
/// Every position this crate stores or reports is a byte offset into the one source text of the
/// file being parsed (decision D2 of the plan). Conversion to lines, columns and code-point
/// offsets is the business of [`crate::filemap::FileMap`]. The newtype keeps byte offsets from
/// being mixed with code-point offsets or columns.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct BytePos(usize);

impl BytePos {
    /// The start of the text.
    pub const ZERO: BytePos = BytePos(0);

    /// The position at byte offset `byte_idx`.
    pub const fn new(byte_idx: usize) -> BytePos {
        BytePos(byte_idx)
    }

    /// The byte offset.
    pub const fn byte_idx(self) -> usize {
        self.0
    }

    /// The position `bytes` bytes further (`String.Pos.Raw.offsetBy`, `p + c`).
    pub const fn offset_by(self, bytes: usize) -> BytePos {
        BytePos(self.0.saturating_add(bytes))
    }

    /// The position `bytes` bytes earlier, stopping at the start (`String.Pos.Raw.unoffsetBy`;
    /// subtraction of naturals).
    pub const fn unoffset_by(self, bytes: usize) -> BytePos {
        BytePos(self.0.saturating_sub(bytes))
    }

    /// `String.Pos.Raw.byteDistance self later`: `later - self` in bytes, `0` when `later` is not
    /// after `self` (subtraction of naturals).
    pub const fn byte_distance(self, later: BytePos) -> usize {
        later.0.saturating_sub(self.0)
    }
}

/// A piece of the source text, from `start` (inclusive) to `stop` (exclusive), in bytes: Lean's
/// `Substring.Raw` without its string.
///
/// Lean's substrings carry the string they point into. Here a span is always read against the
/// source text of the tree it belongs to; where Lean builds a substring of a different string
/// (always the empty substring of `""`, for example in `identComponents?`), this port uses an
/// empty span.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Span {
    /// First byte of the span (`startPos`).
    pub start: BytePos,
    /// One past the last byte of the span (`stopPos`).
    pub stop: BytePos,
}

impl Span {
    /// The span from `start` to `stop`.
    pub const fn new(start: BytePos, stop: BytePos) -> Span {
        Span { start, stop }
    }

    /// The empty span at `pos`.
    pub const fn empty_at(pos: BytePos) -> Span {
        Span {
            start: pos,
            stop: pos,
        }
    }

    /// `Substring.Raw.bsize`: the length in bytes (`0` when `stop` is before `start`).
    pub const fn bsize(self) -> usize {
        self.start.byte_distance(self.stop)
    }

    /// `true` when the span covers no byte.
    pub const fn is_empty(self) -> bool {
        self.bsize() == 0
    }

    /// The text of the span in `source`; `None` when the span does not lie inside `source` on
    /// character boundaries (it then belongs to another text).
    pub fn text(self, source: &str) -> Option<&str> {
        source.get(self.start.byte_idx()..self.stop.byte_idx())
    }
}

/// `Lean.Syntax.Range`: a range of positions, `start` inclusive and `stop` exclusive.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SyntaxRange {
    /// Start of the range.
    pub start: BytePos,
    /// End of the range.
    pub stop: BytePos,
}

impl SyntaxRange {
    /// `Range.contains`: `pos` lies in the range; `include_stop` makes the end inclusive.
    pub fn contains(self, pos: BytePos, include_stop: bool) -> bool {
        self.start <= pos
            && if include_stop {
                pos <= self.stop
            } else {
                pos < self.stop
            }
    }

    /// `Range.bsize`: the length in bytes.
    pub fn bsize(self) -> usize {
        self.start.byte_distance(self.stop)
    }
}

/// `Lean.SourceInfo`: how a piece of syntax relates to the source text.
///
/// The parser puts source information on atoms and identifiers only; the nodes it builds carry
/// [`SourceInfo::None`]. Nodes get other information from quotations and from the delaborator.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SourceInfo {
    /// `SourceInfo.original leading pos trailing endPos`: a token read from the source text.
    ///
    /// `pos .. end_pos` is the token, `trailing` the whitespace and comments after it (it starts
    /// at `end_pos`), `leading` the whitespace before it (it ends at `pos`). The parser produces
    /// every token with an **empty** `leading` at `pos`: Lean infers the leading whitespace
    /// after parsing ([`Syntax::update_leading`]) because the preceding token is not well defined
    /// while the parser may still backtrack. The one exception is the first token of a file (of
    /// the header, or of the first command when the header is empty): the module loop anchors its
    /// leading whitespace at the start of the text (`setLeadingStart`, `Lean/Parser/Module.lean`).
    Original {
        /// Whitespace before the token.
        leading: Span,
        /// Start of the token.
        pos: BytePos,
        /// Whitespace and comments after the token.
        trailing: Span,
        /// End of the token.
        end_pos: BytePos,
    },
    /// `SourceInfo.synthetic pos endPos canonical`: syntax produced by a macro or by Lean itself,
    /// annotated with the span of the original syntax it stands for. `canonical` marks syntax
    /// that should be treated as if the user had written it (hovers, messages). The gold corpus
    /// has synthetic atoms in 148 commands (review-arch F9).
    Synthetic {
        /// Start of the span.
        pos: BytePos,
        /// End of the span.
        end_pos: BytePos,
        /// Treat as user-written.
        canonical: bool,
    },
    /// `SourceInfo.none`: no position.
    #[default]
    None,
}

impl SourceInfo {
    /// `SourceInfo.original` for a token `pos .. end_pos`: the empty leading span at `pos` and
    /// the trailing span `end_pos .. trailing_stop`, **as given**. The token reader makes both
    /// spans with `InputContext.substring`, which clips the stop position to the end of the input
    /// ([`crate::parser::InputContext::substring`], [`crate::token::basic::token_info`]); a
    /// caller that has positions past that end clips them itself.
    pub fn original_token(pos: BytePos, end_pos: BytePos, trailing_stop: BytePos) -> SourceInfo {
        SourceInfo::Original {
            leading: Span::empty_at(pos),
            pos,
            trailing: Span::new(end_pos, trailing_stop),
            end_pos,
        }
    }

    /// `SourceInfo.getPos?`: the start position. With `canonical_only`, non-canonical synthetic
    /// information has no position.
    pub fn get_pos(self, canonical_only: bool) -> Option<BytePos> {
        match self {
            SourceInfo::Original { pos, .. } => Some(pos),
            SourceInfo::Synthetic { pos, canonical, .. } if canonical || !canonical_only => {
                Some(pos)
            }
            _ => None,
        }
    }

    /// `SourceInfo.getTailPos?`: the end position, with the same rule for `canonical_only`.
    pub fn get_tail_pos(self, canonical_only: bool) -> Option<BytePos> {
        match self {
            SourceInfo::Original { end_pos, .. } => Some(end_pos),
            SourceInfo::Synthetic {
                end_pos, canonical, ..
            } if canonical || !canonical_only => Some(end_pos),
            _ => None,
        }
    }

    /// `SourceInfo.getTrailing?`: the trailing whitespace of original information.
    pub fn get_trailing(self) -> Option<Span> {
        match self {
            SourceInfo::Original { trailing, .. } => Some(trailing),
            _ => None,
        }
    }

    /// `SourceInfo.getTrailingTailPos?`: the end of the trailing whitespace if there is trailing
    /// whitespace information, otherwise the end position.
    pub fn get_trailing_tail_pos(self, canonical_only: bool) -> Option<BytePos> {
        match self.get_trailing() {
            Some(trailing) => Some(trailing.stop),
            None => self.get_tail_pos(canonical_only),
        }
    }

    /// `SourceInfo.getRange?`.
    pub fn get_range(self, canonical_only: bool) -> Option<SyntaxRange> {
        Some(SyntaxRange {
            start: self.get_pos(canonical_only)?,
            stop: self.get_tail_pos(canonical_only)?,
        })
    }

    /// `SourceInfo.getRangeWithTrailing?`.
    pub fn get_range_with_trailing(self, canonical_only: bool) -> Option<SyntaxRange> {
        Some(SyntaxRange {
            start: self.get_pos(canonical_only)?,
            stop: self.get_trailing_tail_pos(canonical_only)?,
        })
    }

    /// `SourceInfo.updateTrailing`: original information with another trailing span; other
    /// information unchanged.
    pub fn update_trailing(self, trailing: Span) -> SourceInfo {
        match self {
            SourceInfo::Original {
                leading,
                pos,
                end_pos,
                ..
            } => SourceInfo::Original {
                leading,
                pos,
                trailing,
                end_pos,
            },
            other => other,
        }
    }

    /// `SourceInfo.nonCanonicalSynthetic`: original or synthetic information as non-canonical
    /// synthetic information over the same span.
    pub fn non_canonical_synthetic(self) -> SourceInfo {
        match self {
            SourceInfo::Original { pos, end_pos, .. }
            | SourceInfo::Synthetic { pos, end_pos, .. } => SourceInfo::Synthetic {
                pos,
                end_pos,
                canonical: false,
            },
            SourceInfo::None => SourceInfo::None,
        }
    }

    /// `SourceInfo.fromRef ref canonical`: synthetic information spanning `reference`.
    ///
    /// With `canonical`, the span is taken from canonical positions when both ends have one;
    /// otherwise, and without `canonical`, from any positions (non-canonical result);
    /// `SourceInfo::None` when `reference` has no span.
    pub fn from_ref(reference: &Syntax, canonical: bool) -> SourceInfo {
        if canonical {
            if let (Some(pos), Some(end_pos)) =
                (reference.get_pos(true), reference.get_tail_pos(true))
            {
                return SourceInfo::Synthetic {
                    pos,
                    end_pos,
                    canonical: true,
                };
            }
        }
        match (reference.get_pos(false), reference.get_tail_pos(false)) {
            (Some(pos), Some(end_pos)) => SourceInfo::Synthetic {
                pos,
                end_pos,
                canonical: false,
            },
            _ => SourceInfo::None,
        }
    }
}
