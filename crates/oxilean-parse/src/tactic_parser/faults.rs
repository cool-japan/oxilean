//! Planted faults for the gates of this crate: "the tactic-block tests catch a wrong layout rule"
//! and "the position-mapper tests catch a wrong UTF-16 count".
//!
//! Each [`Fault`] names one wrong implementation of a rule of the tactic-block parser or of the
//! position mapper ([`crate::tokens::PositionMap`]). The unit tests switch one on for the current
//! thread and check that the expectations it must break do break. In a build without `cfg(test)` (the library as everyone uses it) [`active`] is the
//! constant `false`: the faults cannot be switched on and cost nothing.

/// A wrong implementation that can be planted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The newline-layout rule of a tactic sequence is dropped: a line break before a tactic in
    /// the column of the sequence no longer separates two tactics (Lean's `checkColEq >>
    /// checkLinebreakBefore` in `sepByIndent`); only `;` does.
    NoNewlineLayout,
    /// A command inside a command (the declaration after `@[…]`, the command after `open … in`)
    /// saves its own position, the column of its keyword, as the parser did before Lean's rule
    /// was ported: a tactic block below `@[simp] theorem t := by` that is indented past the `@`
    /// but not past `theorem` comes out empty.
    InnerCommandOwnPosition,
    /// The first token of a tactic sequence that a block comment never ending follows is read as
    /// a tactic, as before Lean's rule was ported ([`crate::SeqKind::Unfinished`]): the tactic
    /// runs and its goals are shown over the comment.
    UnfinishedSeqRead,
    /// The last token before a block comment that never ends is read as a tactic where it is
    /// not the first of its sequence, as before Lean's rules were ported
    /// ([`crate::TacticKind::Bare`], [`crate::TacticBlock::cut_token`],
    /// [`crate::SeqKind::Missing`]): it runs, and a `by` right before the comment is an empty
    /// block with "unsolved goals".
    CommentCutRead,
    /// The position mapper counts the UTF-8 bytes of a character as its UTF-16 code units (in
    /// both directions, so round trips still agree): every column after a non-ASCII character
    /// on its line is wrong.
    Utf8AsUtf16,
}

#[cfg(test)]
thread_local! {
    static ACTIVE: std::cell::Cell<Option<Fault>> = const { std::cell::Cell::new(None) };
}

/// Whether `fault` is switched on for this thread.
#[cfg(test)]
pub(crate) fn active(fault: Fault) -> bool {
    ACTIVE.with(|active| active.get() == Some(fault))
}

/// Runs `body` with `fault` switched on for this thread.
#[cfg(test)]
pub(crate) fn with_fault<R>(fault: Fault, body: impl FnOnce() -> R) -> R {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            ACTIVE.with(|active| active.set(None));
        }
    }
    ACTIVE.with(|active| active.set(Some(fault)));
    let _reset = Reset;
    body()
}

/// Whether `fault` is switched on: never, outside the unit tests.
#[cfg(not(test))]
#[inline(always)]
pub(crate) fn active(_fault: Fault) -> bool {
    false
}
