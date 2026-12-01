//! The syntax stack of the parser (`Lean.Parser.SyntaxStack`, `Lean/Parser/Types.lean`).

use super::{Syntax, SyntaxNodeKind};

/// `SyntaxStack`: the stack of syntax a parser run has produced so far, with an inaccessible
/// prefix.
///
/// Parsers push the syntax they produce; `node`-like combinators replace the elements pushed
/// since some earlier size by one node. All sizes and indices of the public interface are
/// **relative to the accessible part**: the first `drop` elements are hidden. The hidden prefix
/// exists for the parser cache: while a cached parser runs, everything that was on the stack
/// before it is hidden, so its result cannot depend on the history (`withCacheFn`). Only the
/// cache combinators of [`crate::parser`] change `drop`.
#[derive(Clone, Debug, Default)]
pub struct SyntaxStack {
    raw: Vec<Syntax>,
    drop: usize,
}

impl SyntaxStack {
    /// `SyntaxStack.empty`.
    pub fn empty() -> SyntaxStack {
        SyntaxStack::default()
    }

    /// `SyntaxStack.size`: the number of accessible elements.
    pub fn size(&self) -> usize {
        self.raw.len().saturating_sub(self.drop)
    }

    /// `SyntaxStack.isEmpty`: no accessible element.
    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }

    /// `SyntaxStack.shrink n`: keeps the first `n` accessible elements (never grows the stack).
    pub fn shrink(&mut self, n: usize) {
        self.raw.truncate(self.drop.saturating_add(n));
    }

    /// `SyntaxStack.push`.
    pub fn push(&mut self, stx: Syntax) {
        self.raw.push(stx);
    }

    /// `SyntaxStack.pop`: removes the top element if one is accessible.
    pub fn pop(&mut self) {
        if self.size() > 0 {
            self.raw.pop();
        }
    }

    /// `SyntaxStack.back`: the top element. `None` when no element is accessible; Lean panics in
    /// that case and continues with `missing`.
    pub fn back(&self) -> Option<&Syntax> {
        if self.size() > 0 {
            self.raw.last()
        } else {
            None
        }
    }

    /// `SyntaxStack.get! i`: the `i`-th accessible element from the bottom. `None` when it is
    /// not accessible; Lean panics in that case and continues with `missing`.
    pub fn get(&self, i: usize) -> Option<&Syntax> {
        if i < self.size() {
            self.raw.get(self.drop + i)
        } else {
            None
        }
    }

    /// `SyntaxStack.extract start stop`: the accessible elements `start .. stop` (clipped to the
    /// stack, as `Array.extract`).
    pub fn extract(&self, start: usize, stop: usize) -> Vec<Syntax> {
        self.accessible_range(start, stop).to_vec()
    }

    /// `SyntaxStack.toSubarray`: the accessible elements, bottom first.
    pub fn as_slice(&self) -> &[Syntax] {
        self.raw.get(self.drop..).unwrap_or(&[])
    }

    /// `stack ++ stxs` (`HAppend SyntaxStack (Array Syntax)`): pushes all of `stxs`.
    pub fn extend(&mut self, stxs: impl IntoIterator<Item = Syntax>) {
        self.raw.extend(stxs);
    }

    fn accessible_range(&self, start: usize, stop: usize) -> &[Syntax] {
        let slice = self.as_slice();
        let stop = stop.min(slice.len());
        slice.get(start..stop).unwrap_or(&[])
    }

    /// The stack step of `ParserState.mkNode k iniStackSz` when a node is built: replaces the
    /// accessible elements from `ini_stack_sz` on by one node of kind `kind` that has them as
    /// children, without source information. (Whether a node or `missing` is pushed depends on
    /// the error state; that decision is [`crate::parser::ParserState::mk_node`].)
    pub fn mk_node(&mut self, kind: SyntaxNodeKind, ini_stack_sz: usize) {
        let args = self.extract(ini_stack_sz, self.size());
        self.shrink(ini_stack_sz);
        self.push(Syntax::mk_node(kind, args));
    }

    /// The length of the underlying array, hidden prefix included (`stack.raw.size`).
    pub(crate) fn raw_size(&self) -> usize {
        self.raw.len()
    }

    /// The number of hidden elements.
    pub(crate) fn drop_count(&self) -> usize {
        self.drop
    }

    /// Sets the number of hidden elements (the body of `withStackDrop`).
    pub(crate) fn set_drop(&mut self, drop: usize) {
        self.drop = drop;
    }
}
