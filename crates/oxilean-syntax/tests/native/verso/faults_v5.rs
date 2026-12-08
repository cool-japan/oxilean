//! **The planted faults of step V5** (gate G-ORC; a module of `tests/native_verso_faults.rs`):
//! one fault or more per ported function of `src/native/verso/commands.rs` (`withPercents`,
//! `metadataBlockFn`, `blockCommandFn`, `linkRefFn`, `footnoteRefFn`).
//!
//! The witnesses are written from the author's labels (`branches.tsv` of AV5; every label used
//! here is one of the 52 the author's `verify.py` checks against Lean's answer, README "Labels:
//! measured and intent"), real Lean's answers and the inputs, before the first run (2026-12-08,
//! progress log of w10-v5); each test checks `witnesses ⊆ broken ⊆ scope`
//! ([`super::check_scoped_in`]). Every case of AV5 reaches a function of the step, so the scope is
//! the step directory.

use super::{covers_any, lean_status, rest_of_input, Answers, NativeCase};
use oxilean_syntax::native::verso::commands::{
    FAULT_BRACKETED_CARET_OK, FAULT_COMMAND_NO_RESTORE, FAULT_FOOTNOTE_NO_OPENER_CHECK,
    FAULT_LINK_REF_MISPLACED_OK, FAULT_META_ANY_COLUMN, FAULT_META_CLOSER_NO_EOI,
    FAULT_META_MISPLACED_OK, FAULT_PERCENTS_NO_TOKEN, FAULT_URL_KEEPS_SPACES,
};

/// The step directory of the author of V5.
const AV5: &str = "AV5";

/// The prefix of the private names of `Lean/DocString/Parser.lean`.
const PRIVATE: &str = "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.";

fn in_av5(fault: &'static str, witness: impl Fn(&NativeCase, &Answers) -> bool) {
    super::check_scoped_in(AV5, fault, witness, |_| true);
}

/// The case applies `function` (a full name, or a private local name after [`PRIVATE`]) as
/// the head of its expression (with or without the ascription's parenthesis).
fn head_is(c: &NativeCase, function: &str) -> bool {
    let e = c.expr.trim_start_matches('(');
    e.starts_with(function)
        || e.strip_prefix(PRIVATE)
            .is_some_and(|r| r.starts_with(function))
}

/// `withPercents` without `%%%` in the token table: a metadata block whose contents end at a
/// closer on the next line is read with `%` as the modulo operator after the last value
/// (`MB-closer-ok`, Lean `ok`, through `metadataBlockFn` itself).
#[test]
fn percents_no_token() {
    in_av5(FAULT_PERCENTS_NO_TOKEN, |c, a| {
        covers_any(c, &["MB-closer-ok"])
            && covers_any(c, &["MB-contents"])
            && head_is(c, "Lean.Doc.Parser.metadataBlockFn")
            && lean_status(a, &c.id) == "ok"
    });
}

/// `blockCommandFn` without `restorePosOnErr`: the error stays where `intro` failed after
/// consuming (`BC-restore-pos`, the function applied directly).
#[test]
fn command_no_restore() {
    in_av5(FAULT_COMMAND_NO_RESTORE, |c, _| {
        covers_any(c, &["BC-restore-pos"]) && head_is(c, "Lean.Doc.Parser.blockCommandFn")
    });
}

/// `bracketedName` accepting `^` after the bracket: `[^…]:` on one line passes the shape check
/// (`LR-bn-caret`, `bracketedName` applied directly).
#[test]
fn bracketed_caret_ok() {
    in_av5(FAULT_BRACKETED_CARET_OK, |c, _| {
        let line = rest_of_input(c).split('\n').next().unwrap_or("");
        let colon_after_first_close = line
            .find(']')
            .is_some_and(|i| line.get(i + 1..).is_some_and(|r| r.starts_with(':')));
        covers_any(c, &["LR-bn-caret"])
            && head_is(c, "linkRefFn.bracketedName")
            && line.starts_with("[^")
            && colon_after_first_close
    });
}

/// `urlFn` keeping the spaces at the end of the line (`LR-url-trailing-spaces`, `urlFn` applied
/// directly: the final position moves).
#[test]
fn url_keeps_spaces() {
    in_av5(FAULT_URL_KEEPS_SPACES, |c, _| {
        let line = rest_of_input(c).split('\n').next().unwrap_or("");
        covers_any(c, &["LR-url-trailing-spaces"])
            && head_is(c, "linkRefFn.urlFn")
            && line.ends_with(' ')
            && !line.trim().is_empty()
    });
}

/// `linkRefFn.atLineStart` accepting a misplaced definition (`LR-misplaced`, applied directly:
/// Lean's error becomes a success).
#[test]
fn link_ref_misplaced_ok() {
    in_av5(FAULT_LINK_REF_MISPLACED_OK, |c, _| {
        covers_any(c, &["LR-misplaced"]) && head_is(c, "linkRefFn.atLineStart")
    });
}

/// `footnoteRefFn` without `notFollowedByFn blockOpenerFn` (`FR-notfollowed-opener`, the
/// function applied directly: Lean's `unexpected block opener` error disappears).
#[test]
fn footnote_no_opener_check() {
    in_av5(FAULT_FOOTNOTE_NO_OPENER_CHECK, |c, _| {
        covers_any(c, &["FR-notfollowed-opener"]) && head_is(c, "Lean.Doc.Parser.footnoteRefFn")
    });
}

/// `metadataBlockFn.atBaseColumn` accepting any column (`MB-base-column-fails`, applied
/// directly: Lean's error becomes a success).
#[test]
fn meta_any_column() {
    in_av5(FAULT_META_ANY_COLUMN, |c, _| {
        covers_any(c, &["MB-base-column-fails"]) && head_is(c, "metadataBlockFn.atBaseColumn")
    });
}

/// `metadataBlockFn.closer` without the `eoiFn` alternative: a closer at the end of the input
/// fails (`MB-closer-trailing-eoi`, Lean `ok`, the closer or the block function applied
/// directly).
#[test]
fn meta_closer_no_eoi() {
    in_av5(FAULT_META_CLOSER_NO_EOI, |c, a| {
        covers_any(c, &["MB-closer-trailing-eoi"])
            && (head_is(c, "metadataBlockFn.closer")
                || head_is(c, "Lean.Doc.Parser.metadataBlockFn"))
            && lean_status(a, &c.id) == "ok"
            && c.ctx.end.is_none()
            && rest_of_input(c).trim_end_matches(' ').ends_with("%%%")
    });
}

/// `metadataBlockFn.atLineStart` accepting a misplaced opener (`MB-misplaced`, applied
/// directly: Lean's error becomes a success).
#[test]
fn meta_misplaced_ok() {
    in_av5(FAULT_META_MISPLACED_OK, |c, _| {
        covers_any(c, &["MB-misplaced"]) && head_is(c, "metadataBlockFn.atLineStart")
    });
}
