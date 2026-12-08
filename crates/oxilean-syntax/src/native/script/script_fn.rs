//! **The function side of `scriptParser`** (`Mathlib/Util/Superscript.lean:76-197`, pinned
//! Mathlib `a855d08be9`): `satisfyTokensFn` with its local `loop`, `partitionPoint`,
//! `scriptFnNoAntiquot` with its local `align`, `alignSubstr`, `alignInfo`, `alignSyntax`, and
//! `scriptParser`'s `fn` (`node kind { fn := withAntiquotFn antiquotP.fn p (antiquotBehavior :=
//! .acceptLhs) }`), each ported as Lean wrote it.
//!
//! The nested run of `scriptFnNoAntiquot` (`:142-143`: `p.run (mkInputContext newStr
//! "<superscript>") c.toParserModuleContext c.tokens (mkParserState newStr)`) goes through
//! [`crate::native::nested::run_nested_on`] (decision N3.2): a fresh context (the outer module
//! context and token table, the default cacheable part) and a fresh state with a fresh cache.
//! `mkInputContext` normalises the line endings of `newStr`
//! ([`InputContext::mk_input_context`]); a mapping whose images contain `'\r'` makes the inner
//! text differ from `newStr`, while the aligns are built from `newStr`'s raw lengths (Lean
//! does the same: author cases `sc-map-image-cr*`, `sc-map-image-crlf`).
//!
//! Planted fault of the family (gate G-ORC, decision N7): [`ALIGN_OFF_BY_ONE`] moves every
//! position that `align` maps through an alignment entry other than the first one byte further.

use crate::grammar::MappingRecord;
use crate::native::faults::active;
use crate::native::nested::run_nested_on;
use crate::parser::{InputContext, ParserContext, ParserState};
use crate::syntax::{BytePos, SourceInfo, Span, Syntax, SyntaxIdent};
use crate::token::basic::{take_while1_fn, take_while_fn};
use crate::token::whitespace;

/// The family's name for its planted faults ([`crate::native::faults::active`]).
pub const SCRIPT: &str = "script";
/// The planted fault of gate G-ORC: `align` off by one (every position mapped through an
/// alignment entry after the first one is one byte further than Lean's).
pub const ALIGN_OFF_BY_ONE: &str = "align-off-by-one";

/// The file name `scriptFnNoAntiquot` gives the inner input (`Superscript.lean:142`).
const INNER_FILE_NAME: &str = "<superscript>";

/// `m.toNormal[ch]?` (`Std.HashMap.get?` on the mapping; the record's pairs are sorted by the
/// special character and unique, as `mkMapping` asserts, `Superscript.lean:54-55`).
pub fn to_normal(m: &MappingRecord, ch: char) -> Option<char> {
    m.to_normal
        .binary_search_by(|[special, _]| special.cmp(&ch))
        .ok()
        .and_then(|i| m.to_normal.get(i))
        .map(|[_, normal]| *normal)
}

/// `m.toNormal.contains ch` (the predicate `scriptFnNoAntiquot` passes to `satisfyTokensFn`,
/// `Superscript.lean:125`).
pub fn to_normal_contains(m: &MappingRecord, ch: char) -> bool {
    to_normal(m, ch).is_some()
}

/// One token of `satisfyTokensFn`: `(a, b, c)` where `a..b` is the run and `b..c` the
/// whitespace after it (`Superscript.lean:70-72`).
pub type Tok = (BytePos, BytePos, BytePos);

/// `satisfyTokensFn p errorMsg many k` (`Mathlib/Util/Superscript.lean:76-96`): a first run of
/// characters satisfying `p` (`takeWhile1Fn p errorMsg`; its failure is the result), the
/// whitespace after it, and with `many` the further runs (`loop`, `:87-95`: `takeWhileFn p`,
/// ended by a run that consumes nothing), each followed by whitespace; then `k toks s`.
///
/// As in Lean, the state after `whitespace` is never tested: a whitespace error (a tab, a lone
/// carriage return, an unterminated comment) stays in the state that the loop continues on and
/// that `k` receives (`k` overwrites it, `:149`).
pub fn satisfy_tokens_fn(
    p: &dyn Fn(char) -> bool,
    error_msg: &str,
    many: bool,
    k: &mut dyn FnMut(Vec<Tok>, &ParserContext, &mut ParserState),
    c: &ParserContext,
    s: &mut ParserState,
) {
    let start = s.pos;
    take_while1_fn(p, error_msg, c, s);
    if s.has_error() {
        return;
    }
    let stop = s.pos;
    whitespace(c, s);
    let mut toks = vec![(start, stop, s.pos)];
    if many {
        // `loop` (`:87-95`), a tail recursion in Lean.
        loop {
            let start = s.pos;
            take_while_fn(p, c, s);
            if s.pos == start {
                k(toks, c, s);
                return;
            }
            let stop = s.pos;
            whitespace(c, s);
            toks.push((start, stop, s.pos));
        }
    } else {
        k(toks, c, s);
    }
}

/// `partitionPoint as leftOfPartition lo hi` (`Mathlib/Util/Superscript.lean:101-110`): given a
/// predicate true for the indexes `< i` and false for `≥ i`, `i`, by binary search (Lean's
/// recursion as a loop; `as[m]!` is in range because `lo ≤ m < hi ≤ as.size`).
pub fn partition_point<T>(
    items: &[T],
    left_of_partition: impl Fn(&T) -> bool,
    lo: usize,
    hi: usize,
) -> usize {
    let (mut lo, mut hi) = (lo, hi);
    while lo < hi {
        let m = (lo + hi) / 2;
        match items.get(m) {
            Some(a) if left_of_partition(a) => lo = m + 1,
            _ => hi = m,
        }
    }
    lo
}

/// The alignment of `scriptFnNoAntiquot` (`Superscript.lean:126-128`): a sorted array of
/// `(from, to)` pairs; positions `from + i` of `newStr` with `from + i < from'` (the next
/// entry's) are mapped to `to + i`.
pub struct Aligns {
    entries: Vec<(BytePos, BytePos)>,
}

impl Aligns {
    /// `align pos` (`Superscript.lean:144-147`): `i := partitionPoint aligns (·.1 ≤ pos)`,
    /// `(a, b) := aligns[i - 1]!`, `pos.unoffsetBy a |>.offsetBy b`. The first entry is
    /// `(0, start)`, so `i ≥ 1` (`aligns[i - 1]!` never takes Lean's default).
    pub fn align(&self, pos: BytePos) -> BytePos {
        let i = partition_point(
            &self.entries,
            |(from, _)| *from <= pos,
            0,
            self.entries.len(),
        );
        let index = i.saturating_sub(1);
        let (a, b) = self
            .entries
            .get(index)
            .copied()
            .unwrap_or((BytePos::ZERO, BytePos::ZERO));
        let aligned =
            BytePos::new(pos.byte_idx().saturating_sub(a.byte_idx())).offset_by(b.byte_idx());
        if index > 0 && active(SCRIPT, ALIGN_OFF_BY_ONE) {
            return aligned.offset_by(1);
        }
        aligned
    }

    /// `alignSubstr ⟨_newStr, start, stop⟩ = c.substring (align start) (align stop)`
    /// (`Superscript.lean:152-153`): the stop clipped to the **outer** end of input.
    pub fn align_substr(&self, c: &ParserContext, span: Span) -> Span {
        c.input
            .substring(self.align(span.start), self.align(span.stop))
    }

    /// `alignInfo` (`Superscript.lean:154-161`).
    pub fn align_info(&self, c: &ParserContext, info: &SourceInfo) -> SourceInfo {
        match info {
            SourceInfo::Original {
                leading,
                pos,
                trailing,
                end_pos,
            } => SourceInfo::Original {
                leading: self.align_substr(c, *leading),
                pos: self.align(*pos),
                trailing: self.align_substr(c, *trailing),
                end_pos: self.align(*end_pos),
            },
            SourceInfo::Synthetic {
                pos,
                end_pos,
                canonical,
            } => SourceInfo::Synthetic {
                pos: self.align(*pos),
                end_pos: self.align(*end_pos),
                canonical: *canonical,
            },
            SourceInfo::None => SourceInfo::None,
        }
    }

    /// `alignSyntax` (`Superscript.lean:163-173`): every information aligned; an atom keeps
    /// its (un-superscripted) value; an identifier gets `alignSubstr rawVal`, read from the
    /// outer input (the crate keeps the raw text of an identifier, not its substring: the
    /// identifier readers build `rawVal` over the token's own range `pos .. endPos` of the
    /// inner input, `mkIdResult`, `Lean/Parser/Basic.lean`, so its aligned substring is the
    /// outer text between the aligned `pos` and `endPos`, the stop clipped to the outer end).
    /// Iterative ([`Syntax::map_infos`]).
    pub fn align_syntax(&self, c: &ParserContext, stx: &Syntax) -> Syntax {
        stx.map_infos(
            &mut |info: &SourceInfo| self.align_info(c, info),
            &mut |ident: &SyntaxIdent| self.align_raw_val(c, ident),
        )
    }

    /// `alignSubstr rawVal` of an identifier as raw text (see [`Aligns::align_syntax`]).
    fn align_raw_val(&self, c: &ParserContext, ident: &SyntaxIdent) -> Box<str> {
        match &ident.info {
            SourceInfo::Original { pos, end_pos, .. }
            | SourceInfo::Synthetic { pos, end_pos, .. } => {
                let span = self.align_substr(c, Span::new(*pos, *end_pos));
                Box::from(c.input.extract(span.start, span.stop))
            }
            SourceInfo::None => ident.raw_val.clone(),
        }
    }
}

/// The un-superscripted text and its alignment (`Superscript.lean:126-141`): for every token
/// `(start, stopTk, stopWs)` the images of its characters, then one space; an entry
/// `(newStr.rawEndPos, pos)` after every character whose image has another UTF-8 size, and one
/// after the space when the whitespace is not exactly one byte (`stopWs - stopTk ≠ 1`, a
/// subtraction of naturals).
pub fn new_str_and_aligns(
    m: &MappingRecord,
    c: &ParserContext,
    toks: &[Tok],
    start: BytePos,
) -> (String, Aligns) {
    let mut new_str = String::new();
    let mut entries = vec![(BytePos::ZERO, start)];
    for &(tok_start, stop_tk, stop_ws) in toks {
        let mut pos = tok_start;
        while pos < stop_tk {
            let ch = c.input.get(pos);
            // `m.toNormal[ch]!`: every character of a run satisfies `m.toNormal.contains`; Lean's
            // default (`Char` default `'A'`) is never taken.
            let ch2 = to_normal(m, ch).unwrap_or('A');
            new_str.push(ch2);
            pos = pos.offset_by(ch.len_utf8());
            if ch.len_utf8() != ch2.len_utf8() {
                entries.push((BytePos::new(new_str.len()), pos));
            }
        }
        new_str.push(' ');
        if stop_ws.byte_idx().saturating_sub(stop_tk.byte_idx()) != 1 {
            entries.push((BytePos::new(new_str.len()), stop_ws));
        }
    }
    (new_str, Aligns { entries })
}

/// `scriptFnNoAntiquot m errorMsg p many` (`Mathlib/Util/Superscript.lean:122-175`).
pub fn script_fn_no_antiquot(
    m: &MappingRecord,
    error_msg: &str,
    p: &crate::parser::ParserFn,
    many: bool,
    c: &ParserContext,
    s: &mut ParserState,
) {
    let start = s.pos;
    let contains = |ch: char| to_normal_contains(m, ch);
    let mut k = |toks: Vec<Tok>, c: &ParserContext, s: &mut ParserState| {
        let (new_str, aligns) = new_str_and_aligns(m, c, &toks, start);
        // `:142`: `mkInputContext newStr "<superscript>"` (line endings normalised, Lean's
        // default); `:143`: `p.run ictx c.toParserModuleContext c.tokens (mkParserState newStr)`.
        let ictx = InputContext::mk_input_context(&new_str, INNER_FILE_NAME, true, None);
        let mut inner = run_nested_on(p, ictx, &new_str, c, s);
        // `:149`: `{ s with pos := align s'.pos, errorMsg := s'.errorMsg }`.
        s.pos = aligns.align(inner.pos);
        s.error_msg = inner.error_msg.take();
        if s.has_error() {
            return;
        }
        // `:174`: `s.pushSyntax (alignSyntax s'.stxStack.back)`; `back` on an empty stack is
        // Lean's panic and `missing` ([`ParserState::stack_back`], recorded on the inner
        // state's standard error, which is handed to the outer state here).
        let back = inner.stack_back();
        let panics = std::mem::take(&mut inner.lean_stderr);
        s.lean_stderr.extend(panics);
        s.push_syntax(aligns.align_syntax(c, &back));
    };
    satisfy_tokens_fn(&contains, error_msg, many, &mut k, c, s);
}
