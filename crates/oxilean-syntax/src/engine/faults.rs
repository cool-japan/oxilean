//! **Planted faults of the engine** (gate G-d of phase 3a): wrong implementations that the
//! real-Lean oracles must catch, each switched on for the current thread only.
//!
//! They exist in the unit tests and in a build with the feature `instrument-faults` (off by
//! default); without either, the internal check `active` is the constant `false` and costs
//! nothing. The tests of `tests/engine_faults.rs` switch one on with `with_fault`, replay the
//! oracle lines of `tests/fixtures/engine/` and require that exactly the lines written down
//! beforehand break (the lists amended after the first run are marked there).

/// A wrong implementation that can be planted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EngineFault {
    /// `orelse`: when `p` fails without consuming, the stack and the position are restored but
    /// the error is kept (Lean's `restore` clears it), so `q` runs on a failed state.
    OrelseKeepsError,
    /// `many`: an iteration that succeeds without consuming ends the loop successfully instead of
    /// failing with "invalid 'many' parser combinator application, …".
    ManyAcceptsNoProgress,
    /// `sepBy`/`sepBy1`: after a separator the next element is optional when trailing separators
    /// are **not** allowed, and required when they are (the rule inverted).
    SepByTrailingInverted,
    /// `checkColGt` compares byte offsets from the start of the line instead of Lean's columns
    /// (code points).
    ColGtCountsBytes,
    /// `node`: on failure the stack is left as the parser left it, not wrapped into the node.
    NodeNoWrapOnFailure,
    /// The engine algebra computes the information of `optionalNoAntiquot` itself (as the
    /// information of its argument, without `toOptional`) instead of taking it from
    /// [`crate::grammar::native_info`]: the two algebras disagree (gate G-b).
    InfoOwnOptional,
    /// The token reader never uses the token cache (the token fault `NoTokenCache`; used as the
    /// "cache off" side of gate G-c, not as a defect).
    NoTokenCache,
    /// Phase 3b (gate G-i): the longest match keeps the **first** of two successful candidates
    /// that tie (same end, same priority) instead of keeping both for a `choice` node.
    LongestMatchFirstOnTie,
    /// Phase 3b (gate G-i): a trailing candidate starts with `lhsPrec = maxPrec` instead of the
    /// left-hand side's precedence, so `checkLhsPrec` never refuses a left-hand side.
    TrailingIgnoresLhsPrec,
    /// Phase 3b (gate G-i): the first-token index looks identifiers up under the wrong
    /// behaviour (`default` and `symbol` exchanged, `both` read as `default`).
    IndexWrongIdentBehavior,
    /// Phase 3c (gate G-o): at a `$`, the category's leading parsers are tried first and the
    /// category antiquotation only when they fail without consuming (`orelse`), instead of the
    /// antiquotation first with the `acceptLhs` behaviour.
    CategoryAntiquotAfterParsers,
    /// Phase 3c (gate G-o): `withAntiquotSuffixSplice` leaves the antiquotation and its suffix
    /// side by side on the stack instead of wrapping them into the `antiquot_suffix_splice` node.
    SuffixSpliceNoWrap,
    /// Phase 3c (gate G-o): `withAntiquotFn` refuses antiquotations outside quotations
    /// (`quotDepth = 0`). Lean reads no depth there (rule E31): the brief's "`$` at depth 0
    /// accepted" is Lean's behaviour, so the planted defect is the refusal.
    AntiquotRefusedAtDepthZero,
    /// Phase 3c (gate G-n, a switch, not a defect): `withCacheFn` neither answers from nor
    /// stores into the parser cache; everything else it does (the hidden stack, `lhsPrec := 0`,
    /// no error) is kept.
    NoParserCache,
    /// Phase 3c (gate G-n, a switch): [`EngineFault::NoParserCache`] and
    /// [`EngineFault::NoTokenCache`] together.
    NoCaches,
    /// Phase 3c (gate G-n): the key of the parser cache is built without the quotation depth
    /// (as if it were always 0).
    ParserCacheKeyWithoutQuotDepth,
    /// Phase 3c (gate G-n): the key of the parser cache is built without the forbidden tokens
    /// (as if there were none).
    ParserCacheKeyWithoutForbidden,
    /// Phase 3c (gate G-n): the key of the parser cache is built without the precedence (as if
    /// it were always 0), so a category parsed at one position under two precedences answers
    /// the second call with the first call's result. The fault of the corpus cache gate that
    /// the gold dump exercises (the quotation depth and the forbidden tokens of the key change
    /// no command of the dump).
    ParserCacheKeyWithoutPrec,
    /// Phase 3c (gate G-n): a token taken from the token cache is checked against the forbidden
    /// tokens (`forbidden token` for a cached atom that is forbidden), where Lean's `tokenFn`
    /// returns the cached token without the check (decision D6).
    TokenCacheChecksForbidden,
    /// Phase 3d (gate G-q): `parserOfStackFn offset` reads the parser name one element below the
    /// named one (`stack.size - offset - 2`; `missing` when there is none).
    ParserOfStackWrongPosition,
    /// Phase 3d (gate G-r, the fault of the corpus gate's "no gap outside phase 3e"):
    /// `parserOfStack` records the named gap `Lean.Parser.parserOfStack` again, as before
    /// phase 3d.
    ParserOfStackGap,
    /// Phase 3d (gate G-q): `withFn f p` (and so `adaptCacheableContext f p`) drops the function's
    /// result and runs `p`'s function unchanged.
    WithFnDropsResult,
    /// Phase 3d (gate G-q): the pretty printer of `Std.Format` treats every group as fitting
    /// (no line is ever broken by the width).
    FormatIgnoresWidth,
    /// Phase 3d (gate G-r, the fault of the timing gate): the command parser of the frontend
    /// waits 1.6 ms before every command, and 2.1 s more before the first command of the
    /// process, so the mean per command and the slowest command both pass their thresholds.
    SlowEngine,
    /// The gatekeeper's fix GK-1 of wave W9: `fieldIdx` is `fieldIdxFn` alone, without Lean's
    /// `withAntiquot (mkAntiquot "fieldIdx" `fieldIdx)` (the engine before the fix), so `x.$f`
    /// loses its `fieldIdx.antiquot` alternative.
    FieldIdxWithoutAntiquot,
    /// The gatekeeper's fix GK-7 of wave W9: `withResetCacheFn` (and with it
    /// `adaptUncacheableContextFn`) runs `p` with a **copy** of the parser cache instead of an
    /// empty one, so a result cached under the old token table, environment or options is
    /// served under the new one (Lean's `withResetCacheFn`, `Lean/Parser/Types.lean:541-544`,
    /// starts from `{}`).
    ParserCacheKeptAcrossReset,
    /// The gatekeeper's fix GK-8 of wave W9: the leading substring of every token covers the
    /// token (`pos .. endPos`) instead of being empty at `pos` (Lean's token functions make it
    /// with `input.toSubstring startPos startPos`, `Lean/Parser/Basic.lean`; the leading
    /// whitespace is inferred only after parsing). No parser function reads a token's leading
    /// substring, so every tree, message and end stays as it is; only the position rules of the
    /// engine pass over the gold dump see it (unlike [`EngineFault::TrailingSpanShort`], whose
    /// trailing substrings the parsers read).
    LeadingSpanOverToken,
    /// GK-8, the gatekeeper's wording ("a fault that moves a token's trailing span"): the
    /// trailing substring of every token with trailing whitespace ends one byte early. The
    /// parsers read the trailing substring (`checkWsBefore`, `checkNoWsBefore`,
    /// `checkLinebreakBefore`), so trees change too; the position rules catch it besides the
    /// tree comparison.
    TrailingSpanShort,
    /// W10 gate G-AQ (the native design, decision N4.2 point 3): `comb::mk_antiquot` ignores its
    /// `is_pseudo_kind` argument (the kind is always `kind.antiquot`, never
    /// `kind.pseudo.antiquot`), so the information of a pseudo-kind antiquotation differs from the
    /// one the toolchain's `mkAntiquot` record gives (`Lean/Parser/Basic.lean:1862`).
    MkAntiquotIgnoresPseudoKind,
    /// W10 (decision N2.6): a planted fault of a hand-written parser ([`crate::native`]), named
    /// by its family (`"nested"`, `"guard"`, `"script"`, …) and a string id the family chooses.
    /// The native code asks [`crate::native::faults::active`]; the families' fault tests
    /// (`tests/native_<family>_faults.rs`) switch one on with `with_fault`. Step S0b plants
    /// `nested`/`shares-cache` (gate G-CACHE-UNIT) and `guard`/`removed` (gate G-DEPTH, unit).
    Native {
        /// The family (the module of [`crate::native`] or one of step 0's helpers).
        family: &'static str,
        /// The fault's id within the family.
        fault: &'static str,
    },
}

#[cfg(any(test, feature = "instrument-faults"))]
thread_local! {
    static ACTIVE: std::cell::Cell<Option<EngineFault>> = const { std::cell::Cell::new(None) };
}

/// Whether `fault` is switched on for this thread.
///
/// The fault is taken by reference: a call site `active(&EngineFault::X)` passes a promoted
/// constant, so it adds no stack slot to the caller's frame (a [`EngineFault`] is 32 bytes since
/// [`EngineFault::Native`] holds two strings, and the frames of the category chain in a debug
/// build are the budget of `tests/engine_depth.rs`).
#[cfg(any(test, feature = "instrument-faults"))]
pub(crate) fn active(fault: &EngineFault) -> bool {
    ACTIVE.with(|active| active.get().as_ref() == Some(fault))
}

/// Whether `fault` is switched on: never, without the unit tests and `instrument-faults`.
#[cfg(not(any(test, feature = "instrument-faults")))]
#[inline(always)]
pub(crate) fn active(_fault: &EngineFault) -> bool {
    false
}

/// Runs `body` with `fault` switched on for this thread (the unit tests and the feature
/// `instrument-faults` only).
#[cfg(any(test, feature = "instrument-faults"))]
pub fn with_fault<R>(fault: EngineFault, body: impl FnOnce() -> R) -> R {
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
