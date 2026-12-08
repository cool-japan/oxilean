//! **The planted faults of step V3a** (gate G-ORC; a module of `tests/native_verso_faults.rs`):
//! one fault per ported function group of `src/native/verso/{recovery,inline}.rs` and the
//! fault of `earlyStopErrorFn` that step V2 could not show (its witnesses reached stubs then).
//!
//! The witnesses are written from the author's labels (`branches.tsv` of AV3a and AV2), real
//! Lean's answers and the inputs, before the first run (2026-12-08, progress log of w10-v3a);
//! each test checks `witnesses ⊆ broken ⊆ scope` ([`super::check_scoped_in`]).

use super::{
    covers_any, lean_status, names_any, reaches_wrapper, rest_of_input, Answers, NativeCase,
};
use oxilean_syntax::native::verso::document::FAULT_EARLY_STOP_IGNORES_RECOVERED;
use oxilean_syntax::native::verso::inline::{
    FAULT_CLOSING_BACKTICKS_LONGER, FAULT_EMPH_DEPTH_NOT_SET, FAULT_MATH_MARKER_NO_NODE,
    FAULT_NO_SPACE_BEFORE_UNICODE, FAULT_REST_OF_LINE_NO_RESTORE,
};
use oxilean_syntax::native::verso::recovery::{
    FAULT_CLOSE_REF_NEWLINE_CUTS, FAULT_HERE_WITH_KEEPS_POS, FAULT_NON_SPACE_KEEPS_STACK,
    FAULT_RECOVER_AT_RECOVERY_POS,
};

/// The functions through which a case of AV3a reaches the inline elements of V3a.
const INLINE_CALLERS: &[&str] = &[
    "emphFn",
    "boldFn",
    "codeFn",
    "mathFn",
    "noSpaceBefore",
    "inlineFn",
    "delimitedInlineFn",
    "textLineFn",
    "paraFn",
    "headerFn",
    "blocksFn",
    "documentFn",
    "docComment",
    "moduleDoc",
];

/// The step directory of the author of V3a.
const AV3A: &str = "AV3a";

fn in_av3a(
    fault: &'static str,
    witness: impl Fn(&NativeCase, &Answers) -> bool,
    scope: impl Fn(&NativeCase) -> bool,
) {
    super::check_scoped_in(AV3A, fault, witness, scope);
}

/// `recoverPendingError` recording the error where the recovery stopped: every case whose
/// recovery skips over input (to a space, to the end of the line, past the line, over a block)
/// records another position.
#[test]
fn recover_at_recovery_pos() {
    in_av3a(
        FAULT_RECOVER_AT_RECOVERY_POS,
        |c, _| {
            covers_any(
                c,
                &[
                    "RLAE-skip-newline",
                    "RWAE-skip-to-space",
                    "REOLAE-skip",
                    "RBAE-skip-to-newline",
                ],
            )
            // Narrowed after the first run: at a newline already the skip does not move, so
            // both positions agree (`av3a-reolae-already-nl`, also `REOL-already-at-nl`).
            && !c.id.ends_with("-already-nl")
        },
        |c| names_any(c, &["recover"]) || names_any(c, INLINE_CALLERS),
    );
}

/// `closeRefNameWith` cutting a name short at a newline (`CRN-newline`).
#[test]
fn close_ref_newline_cuts() {
    in_av3a(
        FAULT_CLOSE_REF_NEWLINE_CUTS,
        |c, _| covers_any(c, &["CRN-newline"]),
        |c| names_any(c, &["closeRefName"]),
    );
}

/// `recoverNonSpaceAtErrPos` keeping what `p` pushed (`RNSAE-shrink-stack`).
#[test]
fn non_space_keeps_stack() {
    in_av3a(
        FAULT_NON_SPACE_KEEPS_STACK,
        |c, _| covers_any(c, &["RNSAE-shrink-stack"]),
        |c| names_any(c, &["recoverNonSpaceAtErrPos"]),
    );
}

/// `recoverHereWith` keeping the position where `p` stopped after consuming
/// (`RHW-consumed-then-fail`).
#[test]
fn here_with_keeps_pos() {
    in_av3a(
        FAULT_HERE_WITH_KEEPS_POS,
        |c, _| covers_any(c, &["RHW-consumed-then-fail"]),
        |c| names_any(c, &["recoverHereWith"]),
    );
}

/// The Unicode spaces that Rust's `char::is_whitespace` knows and Lean's `Char.isWhitespace`
/// does not.
const UNICODE_ONLY_SPACES: &[char] = &[
    '\u{0b}', '\u{0c}', '\u{85}', '\u{a0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}',
    '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}',
    '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}',
];

/// `noSpaceBefore` with Unicode spaces: an emphasis or bold text called directly whose closer
/// follows such a space, and which real Lean closes (`EL-close-nonascii-ws-before`, answer
/// `ok`).
#[test]
fn no_space_before_unicode() {
    in_av3a(
        FAULT_NO_SPACE_BEFORE_UNICODE,
        |c, a| {
            let input = rest_of_input(c);
            covers_any(c, &["EL-close-nonascii-ws-before"])
                && (c.expr.starts_with("Lean.Doc.Parser.emphFn")
                    || c.expr.starts_with("Lean.Doc.Parser.boldFn"))
                && c.ctx.end.is_none()
                && lean_status(a, &c.id) == "ok"
                && UNICODE_ONLY_SPACES
                    .iter()
                    .any(|s| input.contains(&format!("{s}_")) || input.contains(&format!("{s}*")))
        },
        |c| names_any(c, INLINE_CALLERS),
    );
}

/// The content of an emphasis keeping the outer depth: a nested opener of the same kind that
/// Lean refuses for lack of room is read as a new element (`EL-no-room-inside`).
#[test]
fn emph_depth_not_set() {
    in_av3a(
        FAULT_EMPH_DEPTH_NOT_SET,
        // Narrowed after the first run: where the outer context itself has no room for the
        // other kind (`EL-other-depth-kept`), the setter does not decide it.
        |c, _| {
            covers_any(c, &["EL-no-room-inside"])
                && !covers_any(c, &["EL-other-depth-kept"])
                && !reaches_wrapper(c)
        },
        |c| names_any(c, INLINE_CALLERS),
    );
}

/// `closingBackticks` closing with a longer run: the direct cases of a longer run
/// (`CD-closing-longer` on `closingBackticks`).
#[test]
fn closing_backticks_longer() {
    in_av3a(
        FAULT_CLOSING_BACKTICKS_LONGER,
        |c, _| covers_any(c, &["CD-closing-longer"]) && names_any(c, &["closingBackticks"]),
        |c| names_any(c, &["closingBackticks", "contentAndCloser"]) || names_any(c, INLINE_CALLERS),
    );
}

/// `restOfLine` without the restore: the recovery of unclosed code called directly or through
/// `codeFn` (`CD-restofline`), outside the doc comment wrappers (whose `parseFailure` hides the
/// content).
#[test]
fn rest_of_line_no_restore() {
    in_av3a(
        FAULT_REST_OF_LINE_NO_RESTORE,
        |c, _| covers_any(c, &["CD-restofline"]) && !reaches_wrapper(c),
        |c| names_any(c, &["contentAndCloser"]) || names_any(c, INLINE_CALLERS),
    );
}

/// `mathFn` without the node `inlineMathMarker`: every inline math element Lean parses
/// (`MA-inline-ok`, answer `ok`) outside the doc comment wrappers.
#[test]
fn math_marker_no_node() {
    in_av3a(
        FAULT_MATH_MARKER_NO_NODE,
        |c, a| {
            covers_any(c, &["MA-inline-ok"]) && !reaches_wrapper(c) && lean_status(a, &c.id) == "ok"
        },
        |c| names_any(c, INLINE_CALLERS),
    );
}

/// `earlyStopErrorFn` setting the error although a recovered error is at its position (the
/// fault step V2 could not show; AV2 `ES-recovered-skip`), outside the doc comment wrappers.
#[test]
fn early_stop_ignores_recovered() {
    super::check_scoped_in(
        "AV2",
        FAULT_EARLY_STOP_IGNORES_RECOVERED,
        |c, _| covers_any(c, &["ES-recovered-skip"]) && !reaches_wrapper(c),
        |c| {
            names_any(
                c,
                &["documentFn", "earlyStopErrorFn", "docComment", "moduleDoc"],
            )
        },
    );
}
