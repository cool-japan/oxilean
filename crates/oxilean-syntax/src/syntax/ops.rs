//! Tree operations: positions, head and tail information, trailing whitespace, antiquotation
//! recognisers, traversal, reprinting and the two equalities.
//!
//! Sources: `Init/Prelude.lean` (`getHeadInfo?`, `getPos?`, `getTailPos?`), `Init/Meta/Defs.lean`
//! (`getTailInfo?`, `setTailInfo`, `setHeadInfo`, `unsetTrailing`, `getSubstring?`, `structEq`),
//! `Lean/Syntax.lean` (`updateLeading`, `updateTrailing`, `reprint`, `hasMissing`, `getRange?`,
//! the antiquotation helpers, `eqWithInfo`).

use super::{kinds, BytePos, SourceInfo, Span, Syntax, SyntaxNodeKind, SyntaxRange};
use crate::name::{Name, NameView};
use std::sync::OnceLock;

impl Syntax {
    /// `Syntax.getHeadInfo?`: the first source information from the front: that of an atom or
    /// identifier, that of a node if it has any, otherwise that of the first child that has one.
    pub fn get_head_info_opt(&self) -> Option<SourceInfo> {
        match self {
            Syntax::Atom(atom) => Some(atom.info),
            Syntax::Ident(ident) => Some(ident.info),
            Syntax::Node(node) => match node.info {
                SourceInfo::None => node.args.iter().find_map(Syntax::get_head_info_opt),
                info => Some(info),
            },
            Syntax::Missing => None,
        }
    }

    /// `Syntax.getHeadInfo`: [`Syntax::get_head_info_opt`] or [`SourceInfo::None`].
    pub fn get_head_info(&self) -> SourceInfo {
        self.get_head_info_opt().unwrap_or(SourceInfo::None)
    }

    /// `Syntax.getTailInfo?`: the first source information from the back.
    pub fn get_tail_info_opt(&self) -> Option<SourceInfo> {
        match self {
            Syntax::Atom(atom) => Some(atom.info),
            Syntax::Ident(ident) => Some(ident.info),
            Syntax::Node(node) => match node.info {
                SourceInfo::None => node.args.iter().rev().find_map(Syntax::get_tail_info_opt),
                info => Some(info),
            },
            Syntax::Missing => None,
        }
    }

    /// `Syntax.getTailInfo`: [`Syntax::get_tail_info_opt`] or [`SourceInfo::None`].
    pub fn get_tail_info(&self) -> SourceInfo {
        self.get_tail_info_opt().unwrap_or(SourceInfo::None)
    }

    /// `Syntax.getPos?`: the start position: the position of the head information.
    pub fn get_pos(&self, canonical_only: bool) -> Option<BytePos> {
        self.get_head_info().get_pos(canonical_only)
    }

    /// `Syntax.getTailPos?`: the end position.
    ///
    /// Not the mirror image of [`Syntax::get_pos`]: a node whose own information gives no end
    /// position (it is `None`, or non-canonical synthetic while `canonical_only` is set) is
    /// searched through its children from the back, whereas `get_pos` stops at a node that has
    /// information of its own.
    pub fn get_tail_pos(&self, canonical_only: bool) -> Option<BytePos> {
        let info = match self {
            Syntax::Atom(atom) => atom.info,
            Syntax::Ident(ident) => ident.info,
            Syntax::Node(node) => node.info,
            Syntax::Missing => return None,
        };
        if let Some(pos) = info.get_tail_pos(canonical_only) {
            return Some(pos);
        }
        match self {
            Syntax::Node(node) => node
                .args
                .iter()
                .rev()
                .find_map(|arg| arg.get_tail_pos(canonical_only)),
            _ => None,
        }
    }

    /// `Syntax.getRange?`: start and end position, when both exist.
    pub fn get_range(&self, canonical_only: bool) -> Option<SyntaxRange> {
        Some(SyntaxRange {
            start: self.get_pos(canonical_only)?,
            stop: self.get_tail_pos(canonical_only)?,
        })
    }

    /// `Syntax.getTrailing?`: the trailing whitespace of the tail information.
    pub fn get_trailing(&self) -> Option<Span> {
        self.get_tail_info().get_trailing()
    }

    /// `Syntax.getTrailingSize`: the length in bytes of the trailing whitespace (`0` if none).
    pub fn get_trailing_size(&self) -> usize {
        self.get_trailing().map_or(0, Span::bsize)
    }

    /// `Syntax.getTrailingTailPos?`: the end of the trailing whitespace of the tail information.
    pub fn get_trailing_tail_pos(&self, canonical_only: bool) -> Option<BytePos> {
        self.get_tail_info().get_trailing_tail_pos(canonical_only)
    }

    /// `Syntax.getRangeWithTrailing?`.
    pub fn get_range_with_trailing(&self, canonical_only: bool) -> Option<SyntaxRange> {
        Some(SyntaxRange {
            start: self.get_pos(canonical_only)?,
            stop: self.get_trailing_tail_pos(canonical_only)?,
        })
    }

    /// `Syntax.getSubstring?`: the span of the source covered by the syntax, with or without the
    /// leading whitespace of its first token and the trailing whitespace of its last one. Only
    /// when both head and tail information are original.
    pub fn get_substring(&self, with_leading: bool, with_trailing: bool) -> Option<Span> {
        match (self.get_head_info(), self.get_tail_info()) {
            (
                SourceInfo::Original { leading, pos, .. },
                SourceInfo::Original {
                    trailing, end_pos, ..
                },
            ) => Some(Span::new(
                if with_leading { leading.start } else { pos },
                if with_trailing {
                    trailing.stop
                } else {
                    end_pos
                },
            )),
            _ => None,
        }
    }

    /// `Syntax.setTailInfoAux`: `None` when the syntax has no atom or identifier to carry it.
    fn set_tail_info_aux(&self, info: SourceInfo) -> Option<Syntax> {
        match self {
            Syntax::Atom(atom) => Some(Syntax::atom(info, &atom.val)),
            Syntax::Ident(ident) => Some(Syntax::ident(
                info,
                &ident.raw_val,
                ident.val.clone(),
                ident.preresolved.clone(),
            )),
            Syntax::Node(node) => {
                // `updateLast`: the last child, from the back, that accepts the information.
                for i in (0..node.args.len()).rev() {
                    if let Some(new_arg) = node.args[i].set_tail_info_aux(info) {
                        let mut args = node.args.clone();
                        args[i] = new_arg;
                        return Some(Syntax::node(node.info, node.kind.clone(), args));
                    }
                }
                None
            }
            Syntax::Missing => None,
        }
    }

    /// `Syntax.setTailInfo info`: replaces the information of the last atom or identifier. The
    /// information of nodes on the way is neither read nor changed (unlike
    /// [`Syntax::get_tail_info`], which stops at a node that has information). Unchanged when the
    /// tree has no atom or identifier.
    pub fn set_tail_info(&self, info: SourceInfo) -> Syntax {
        self.set_tail_info_aux(info).unwrap_or_else(|| self.clone())
    }

    /// `Syntax.setHeadInfoAux`.
    fn set_head_info_aux(&self, info: SourceInfo) -> Option<Syntax> {
        match self {
            Syntax::Atom(atom) => Some(Syntax::atom(info, &atom.val)),
            Syntax::Ident(ident) => Some(Syntax::ident(
                info,
                &ident.raw_val,
                ident.val.clone(),
                ident.preresolved.clone(),
            )),
            Syntax::Node(node) => {
                // `updateFirst`: the first child that accepts the information.
                for i in 0..node.args.len() {
                    if let Some(new_arg) = node.args[i].set_head_info_aux(info) {
                        let mut args = node.args.clone();
                        args[i] = new_arg;
                        return Some(Syntax::node(node.info, node.kind.clone(), args));
                    }
                }
                None
            }
            Syntax::Missing => None,
        }
    }

    /// `Syntax.setHeadInfo info`: replaces the information of the first atom or identifier.
    pub fn set_head_info(&self, info: SourceInfo) -> Syntax {
        self.set_head_info_aux(info).unwrap_or_else(|| self.clone())
    }

    /// `Syntax.unsetTrailing`: makes the trailing whitespace of the tail information empty (its
    /// start is kept, so the result is still something the parser could have produced).
    pub fn unset_trailing(&self) -> Syntax {
        match self.get_tail_info() {
            SourceInfo::Original {
                leading,
                pos,
                trailing,
                end_pos,
            } => self.set_tail_info(SourceInfo::Original {
                leading,
                pos,
                trailing: Span::empty_at(trailing.start),
                end_pos,
            }),
            _ => self.clone(),
        }
    }

    /// `Syntax.updateTrailing trailing`: sets the trailing whitespace of the last leaf, always
    /// descending into the **last** child (a tree whose last leaf is not original is unchanged).
    pub fn update_trailing(&self, trailing: Span) -> Syntax {
        match self {
            Syntax::Atom(atom) => Syntax::atom(atom.info.update_trailing(trailing), &atom.val),
            Syntax::Ident(ident) => Syntax::ident(
                ident.info.update_trailing(trailing),
                &ident.raw_val,
                ident.val.clone(),
                ident.preresolved.clone(),
            ),
            Syntax::Node(node) => match node.args.last() {
                None => self.clone(),
                Some(last) => {
                    let mut args = node.args.clone();
                    let i = args.len() - 1;
                    args[i] = last.update_trailing(trailing);
                    Syntax::node(node.info, node.kind.clone(), args)
                }
            },
            Syntax::Missing => Syntax::Missing,
        }
    }

    /// `Syntax.getHead?`: the first atom or identifier that has a position, or the first node
    /// that has information of its own.
    pub fn get_head(&self) -> Option<&Syntax> {
        match self {
            Syntax::Atom(atom) => atom.info.get_pos(false).map(|_| self),
            Syntax::Ident(ident) => ident.info.get_pos(false).map(|_| self),
            Syntax::Node(node) => match node.info {
                SourceInfo::None => node.args.iter().find_map(Syntax::get_head),
                _ => Some(self),
            },
            Syntax::Missing => None,
        }
    }

    /// `Syntax.copyHeadTailInfoFrom target source`: `self` with the head and tail information of
    /// `source`.
    pub fn copy_head_tail_info_from(&self, source: &Syntax) -> Syntax {
        self.set_head_info(source.get_head_info())
            .set_tail_info(source.get_tail_info())
    }

    /// `Syntax.structEq`, Lean's `==` on syntax: equal shape, kinds, atom texts, identifier raw
    /// texts, names and preresolved bindings; **source information is ignored**.
    pub fn struct_eq(&self, other: &Syntax) -> bool {
        match (self, other) {
            (Syntax::Missing, Syntax::Missing) => true,
            (Syntax::Node(a), Syntax::Node(b)) => {
                a.kind == b.kind
                    && a.args.len() == b.args.len()
                    && a.args.iter().zip(&b.args).all(|(x, y)| x.struct_eq(y))
            }
            (Syntax::Atom(a), Syntax::Atom(b)) => a.val == b.val,
            (Syntax::Ident(a), Syntax::Ident(b)) => {
                a.raw_val == b.raw_val && a.val == b.val && a.preresolved == b.preresolved
            }
            _ => false,
        }
    }

    /// `Syntax.eqWithInfo`: [`Syntax::struct_eq`] and equal source information everywhere.
    pub fn eq_with_info(&self, other: &Syntax) -> bool {
        match (self, other) {
            (Syntax::Missing, Syntax::Missing) => true,
            (Syntax::Node(a), Syntax::Node(b)) => {
                a.info == b.info
                    && a.kind == b.kind
                    && a.args.len() == b.args.len()
                    && a.args.iter().zip(&b.args).all(|(x, y)| x.eq_with_info(y))
            }
            (Syntax::Atom(a), Syntax::Atom(b)) => a.info == b.info && a.val == b.val,
            (Syntax::Ident(a), Syntax::Ident(b)) => {
                a.info == b.info
                    && a.raw_val == b.raw_val
                    && a.val == b.val
                    && a.preresolved == b.preresolved
            }
            _ => false,
        }
    }

    /// `Syntax.topDown`: every node and leaf, parents before children, left to right. With
    /// `first_choice_only`, only the first alternative of a choice node is visited.
    pub fn top_down(&self, first_choice_only: bool) -> TopDown<'_> {
        TopDown {
            stack: vec![self],
            first_choice_only,
        }
    }

    /// `Syntax.hasMissing`: the tree contains `missing`. A tree from the parser contains one
    /// exactly when there was a parse error (`ParserState.mkNode`).
    pub fn has_missing(&self) -> bool {
        self.top_down(false).any(Syntax::is_missing)
    }

    /// `Syntax.reprint`: the source text the tree was parsed from: for every atom and identifier
    /// its leading whitespace, its text and its trailing whitespace (a leaf without original
    /// information is printed with a space on each side). `source` is the text the positions
    /// refer to. `None` when the alternatives of a choice node do not print the same text, or
    /// when a span does not lie in `source`.
    pub fn reprint(&self, source: &str) -> Option<String> {
        fn leaf(out: &mut String, info: SourceInfo, val: &str, source: &str) -> Option<()> {
            match info {
                SourceInfo::Original {
                    leading, trailing, ..
                } => {
                    out.push_str(leading.text(source)?);
                    out.push_str(val);
                    out.push_str(trailing.text(source)?);
                }
                _ => {
                    out.push(' ');
                    out.push_str(val);
                    out.push(' ');
                }
            }
            Some(())
        }
        let mut out = String::new();
        for stx in self.top_down(true) {
            match stx {
                Syntax::Atom(atom) => leaf(&mut out, atom.info, &atom.val, source)?,
                Syntax::Ident(ident) => leaf(&mut out, ident.info, &ident.raw_val, source)?,
                Syntax::Node(node) if node.kind == *kinds::choice() => {
                    // The traversal prints the first alternative; the others must agree with it.
                    let first = node
                        .args
                        .first()
                        .unwrap_or(&super::MISSING)
                        .reprint(source)?;
                    for arg in node.args.iter().skip(1) {
                        if arg.reprint(source)? != first {
                            return None;
                        }
                    }
                }
                _ => {}
            }
        }
        Some(out)
    }

    /// `Syntax.updateLeading`: fills in the leading whitespace of every token, which the parser
    /// leaves empty, from the trailing whitespace of the token before it.
    ///
    /// Tokens are visited in source order. For each atom or identifier with original
    /// information, its trailing whitespace is cut at its first newline (`chooseNiceTrailStop`:
    /// the rest of a comment or blank line belongs to the next token), and its leading whitespace
    /// starts where the trailing whitespace of the previous token now stops (at `0` for the first
    /// token). After this, [`Syntax::reprint`] gives back the source text from the start up to
    /// the first newline after the last token (that newline and what follows it are left for the
    /// token that comes next in the file). `source` is the text the positions refer to.
    pub fn update_leading(&self, source: &str) -> Syntax {
        fn fix(info: SourceInfo, last_stop: &mut BytePos, source: &str) -> Option<SourceInfo> {
            let SourceInfo::Original {
                leading,
                pos,
                trailing,
                end_pos,
            } = info
            else {
                return None;
            };
            let trail_stop = match trailing.text(source).and_then(|text| text.find('\n')) {
                Some(offset) => trailing.start.offset_by(offset),
                None => trailing.stop,
            };
            let new_info = SourceInfo::Original {
                leading: Span::new(*last_stop, leading.stop),
                pos,
                trailing: Span::new(trailing.start, trail_stop),
                end_pos,
            };
            *last_stop = trail_stop;
            Some(new_info)
        }
        fn go(stx: &Syntax, last_stop: &mut BytePos, source: &str) -> Syntax {
            match stx {
                Syntax::Atom(atom) => match fix(atom.info, last_stop, source) {
                    Some(info) => Syntax::atom(info, &atom.val),
                    None => stx.clone(),
                },
                Syntax::Ident(ident) => match fix(ident.info, last_stop, source) {
                    Some(info) => Syntax::ident(
                        info,
                        &ident.raw_val,
                        ident.val.clone(),
                        ident.preresolved.clone(),
                    ),
                    None => stx.clone(),
                },
                Syntax::Node(node) => {
                    let args = node
                        .args
                        .iter()
                        .map(|arg| go(arg, last_stop, source))
                        .collect();
                    Syntax::node(node.info, node.kind.clone(), args)
                }
                Syntax::Missing => Syntax::Missing,
            }
        }
        let mut last_stop = BytePos::ZERO;
        go(self, &mut last_stop, source)
    }

    /// `Syntax.isAntiquot`: a node whose kind ends in the component `antiquot`.
    pub fn is_antiquot(&self) -> bool {
        matches!(self, Syntax::Node(node) if node.kind.last_str() == Some("antiquot"))
    }

    /// `Syntax.isAntiquots`: an antiquotation, or a non-empty choice node all of whose
    /// alternatives are antiquotations. Used by `orelse` to merge antiquotations of several
    /// kinds into one choice node.
    pub fn is_antiquots(&self) -> bool {
        self.is_antiquot()
            || (self.is_of_kind(kinds::choice())
                && self.get_num_args() > 0
                && self.get_args().iter().all(Syntax::is_antiquot))
    }

    /// `Syntax.getCanonicalAntiquot`: the first alternative of a choice node, otherwise the
    /// syntax itself.
    pub fn get_canonical_antiquot(&self) -> &Syntax {
        if self.is_of_kind(kinds::choice()) {
            self.get_arg(0)
        } else {
            self
        }
    }

    /// `Syntax.antiquotKind?`: for an antiquotation node, the kind it stands for and whether that
    /// is a pseudo-kind: `k.pseudo.antiquot` gives `(k, true)`, `k.antiquot` gives `(k, false)`.
    pub fn antiquot_kind(&self) -> Option<(SyntaxNodeKind, bool)> {
        let Syntax::Node(node) = self else {
            return None;
        };
        match node.kind.view() {
            NameView::Str(prefix, "antiquot") => match prefix.view() {
                NameView::Str(kind, "pseudo") => Some((kind.clone(), true)),
                _ => Some((prefix.clone(), false)),
            },
            _ => None,
        }
    }

    /// `Syntax.antiquotKinds`: the kinds of an antiquotation or of the alternatives of a choice
    /// node.
    pub fn antiquot_kinds(&self) -> Vec<(SyntaxNodeKind, bool)> {
        if self.is_of_kind(kinds::choice()) {
            self.get_args()
                .iter()
                .filter_map(Syntax::antiquot_kind)
                .collect()
        } else {
            self.antiquot_kind().into_iter().collect()
        }
    }

    fn kind_with_suffix(&self, suffix: &str) -> Option<&Name> {
        match self {
            Syntax::Node(node) => match node.kind.view() {
                NameView::Str(prefix, last) if last == suffix => Some(prefix),
                _ => None,
            },
            _ => None,
        }
    }

    /// `Syntax.antiquotSpliceKind?`: the kind `k` of a splice node `k.antiquot_scope`
    /// (`$[…]*`, `$[…]?`).
    pub fn antiquot_splice_kind(&self) -> Option<&SyntaxNodeKind> {
        self.kind_with_suffix("antiquot_scope")
    }

    /// `Syntax.isAntiquotSplice`.
    pub fn is_antiquot_splice(&self) -> bool {
        self.antiquot_splice_kind().is_some()
    }

    /// `Syntax.antiquotSuffixSplice?`: the kind `k` of a node `k.antiquot_suffix_splice`
    /// (`$x,*`, `$x*`, `$x?`).
    pub fn antiquot_suffix_splice(&self) -> Option<&SyntaxNodeKind> {
        self.kind_with_suffix("antiquot_suffix_splice")
    }

    /// `Syntax.isAntiquotSuffixSplice`.
    pub fn is_antiquot_suffix_splice(&self) -> bool {
        self.antiquot_suffix_splice().is_some()
    }

    /// `Syntax.isTokenAntiquot`: a node of kind `` `token_antiquot ``.
    pub fn is_token_antiquot(&self) -> bool {
        matches!(self, Syntax::Node(node) if node.kind.eq_str("token_antiquot"))
    }

    /// `Syntax.isAnyAntiquot`.
    pub fn is_any_antiquot(&self) -> bool {
        self.is_antiquot()
            || self.is_antiquot_splice()
            || self.is_antiquot_suffix_splice()
            || self.is_token_antiquot()
    }

    /// `Syntax.isEscapedAntiquot`: the second child (the nesting `$`s) is not empty.
    pub fn is_escaped_antiquot(&self) -> bool {
        !self.get_arg(1).get_args().is_empty()
    }

    /// `Syntax.unescapeAntiquot`: an antiquotation with one nesting `$` removed; anything else
    /// unchanged.
    pub fn unescape_antiquot(&self) -> Syntax {
        if self.is_antiquot() {
            let nesting = self.get_arg(1).get_args();
            let fewer = nesting[..nesting.len().saturating_sub(1)].to_vec();
            self.set_arg(1, Syntax::mk_null_node(fewer))
        } else {
            self.clone()
        }
    }

    /// `Syntax.isQuot`: a node whose kind ends in the component `quot`, or
    /// `Lean.Parser.Term.dynamicQuot`.
    pub fn is_quot(&self) -> bool {
        static DYNAMIC_QUOT: OnceLock<Name> = OnceLock::new();
        let dynamic_quot = DYNAMIC_QUOT
            .get_or_init(|| Name::from_parts(&["Lean", "Parser", "Term", "dynamicQuot"]));
        match self {
            Syntax::Node(node) => {
                node.kind.last_str() == Some("quot") || node.kind == *dynamic_quot
            }
            _ => false,
        }
    }
}

/// The iterator of [`Syntax::top_down`].
#[derive(Clone, Debug)]
pub struct TopDown<'a> {
    stack: Vec<&'a Syntax>,
    first_choice_only: bool,
}

impl<'a> Iterator for TopDown<'a> {
    type Item = &'a Syntax;

    fn next(&mut self) -> Option<&'a Syntax> {
        let stx = self.stack.pop()?;
        if let Syntax::Node(node) = stx {
            if self.first_choice_only && node.kind == *kinds::choice() {
                // Lean visits `args[0]!`, which is `missing` for a choice node without children.
                self.stack
                    .push(node.args.first().unwrap_or(&super::MISSING));
            } else {
                self.stack.extend(node.args.iter().rev());
            }
        }
        Some(stx)
    }
}
