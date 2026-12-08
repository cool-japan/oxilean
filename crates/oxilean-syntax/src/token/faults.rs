//! Planted faults for the gate "the oracle catches a wrong implementation" (task 1.3, gate 3).
//!
//! Each [`Fault`] names one wrong implementation of a rule of the token reader. The unit tests of
//! this module switch one on for the current thread and replay the real-Lean oracle, which must
//! then report differences. In a build without `cfg(test)` (the library as everyone uses it)
//! [`active`] is the constant `false`: the faults cannot be switched on and cost nothing.

/// A wrong implementation that can be planted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The token table returns the **first** (shortest) token that matches instead of the
    /// longest (rule E1, maximal munch).
    FirstMatch,
    /// `isToken` compares with `>` instead of `≥`: an identifier wins a tie against a token.
    IdentWinsTie,
    /// The trailing whitespace of a token is stored as its leading whitespace (and its trailing
    /// is empty): trivia attached to the wrong side.
    TrailingAsLeading,
    /// A cache hit of `tokenFn` checks the forbidden tokens (Lean's cache ignores them, D6).
    CacheChecksForbidden,
    /// Whitespace is Rust's `char::is_whitespace` instead of Lean's `Char.isWhitespace`.
    UnicodeWhitespace,
    /// `tokenFn` never uses the token cache.
    NoTokenCache,
    /// The token cache hits whenever the position lies in the cached token's range
    /// (`start ≤ pos < stop`) instead of only at its start (Verifier 1's `tok-cache-range`).
    CacheRange,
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
