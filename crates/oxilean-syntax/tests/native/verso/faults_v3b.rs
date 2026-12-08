//! **The planted faults of step V3b** (gate G-ORC; a module of `tests/native_verso_faults.rs`):
//! one fault or more per ported function of `src/native/verso/{args,links}.rs`, and the native
//! depth guard of `roleFn.nonBracketed` (gate G-DEPTH, unit).
//!
//! The witnesses are written from the author's labels (`branches.tsv` of AV3b), real Lean's
//! answers and the inputs, before the first run (2026-12-08, progress log of w10-v3b); each test
//! checks `witnesses ⊆ broken ⊆ scope` ([`super::check_scoped_in`]).

use super::harness::oracle::{replay, Outcome};
use super::{covers_any, fixtures_of, lean_status, names_any, Answers, NativeCase};
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::faults::{GUARD, REMOVED};
use oxilean_syntax::native::verso::args::{
    FAULT_ARGS_NO_TRAILING_SEP, FAULT_GUARD_SAME_LINE_OFF, FAULT_NAMED_EATS_ANY_WS,
    FAULT_NO_SPACE_ACCEPTS_SPACE, FAULT_PARENS_IGNORE_CLOSE_PAREN, FAULT_REF_NAME_TAB,
};
use oxilean_syntax::native::verso::links::{
    FAULT_FOOTNOTE_EOL_RECOVERY, FAULT_IMAGE_ALT_CROSSES_NEWLINE, FAULT_LINK_CONTENT_NOT_IN_LINK,
    FAULT_NO_CONTENT_TWO, FAULT_ROLE_CLOSER_NO_ATOM, FAULT_TARGET_KEEPS_EXPECTED,
};

/// The step directory of the author of V3b.
const AV3B: &str = "AV3b";

/// The functions through which a case of AV3b reaches the inline and block parsers that call
/// the ported functions (roles, links, images and footnotes are inline elements; the stub of
/// `blockCommandFn` runs `nameAndArgsFn`, the stub of `footnoteRefFn` runs `refNameFn`).
const CALLERS: &[&str] = &[
    "inlineFn",
    "delimitedInlineFn",
    "textLineFn",
    "paraFn",
    "headerFn",
    "blocksFn",
    "documentFn",
    "docComment",
    "moduleDoc",
    "emphFn",
    "boldFn",
];

/// The functions of `args.rs` and their callers in `links.rs` (roles).
const ARG_FUNCTIONS: &[&str] = &[
    "argFn",
    "argsFn",
    "nameAndArgsFn",
    "guardSameLine",
    "nameArgWhitespace",
    "roleFn",
];

/// The functions of `links.rs` (a link's content holds roles and images).
const LINK_FUNCTIONS: &[&str] = &[
    "linkFn",
    "footnoteFn",
    "linkTargetFn",
    "imageFn",
    "roleFn",
    "refNameFn",
];

fn in_av3b(
    fault: &'static str,
    witness: impl Fn(&NativeCase, &Answers) -> bool,
    scope: impl Fn(&NativeCase) -> bool,
) {
    super::check_scoped_in(AV3B, fault, witness, scope);
}

fn reaches_args(c: &NativeCase) -> bool {
    names_any(c, ARG_FUNCTIONS) || names_any(c, CALLERS) || names_any(c, &["linkFn"])
}

fn reaches_links(c: &NativeCase) -> bool {
    names_any(c, LINK_FUNCTIONS) || names_any(c, CALLERS)
}

/// `argFn.noSpace` accepting a space after the sign (`AF-flag-space-after-sign`: Lean records
/// `expected no space before`).
#[test]
fn no_space_accepts_space() {
    in_av3b(
        FAULT_NO_SPACE_ACCEPTS_SPACE,
        |c, _| covers_any(c, &["AF-flag-space-after-sign"]),
        reaches_args,
    );
}

/// `argFn.withParens` whose recovery does not stop at `)` (`AF-paren-closes-rparen`).
#[test]
fn parens_ignore_close_paren() {
    in_av3b(
        FAULT_PARENS_IGNORE_CLOSE_PAREN,
        // Narrowed after the first run: not where `closes` holds for `)` anyway
        // (`isRefNameChar`) and not where `end=` cuts the input before the `)` (`-endin-`).
        |c, _| {
            covers_any(c, &["AF-paren-closes-rparen"])
                && !names_any(c, &["isRefNameChar"])
                && !c.id.contains("-endin-")
        },
        reaches_args,
    );
}

/// `guardSameLine` never failing: every direct case where Lean reports `argument on the same
/// line` (`GSL-after-newline`, `GSL-consumed-line-end`).
#[test]
fn guard_same_line_off() {
    in_av3b(
        FAULT_GUARD_SAME_LINE_OFF,
        |c, a| {
            covers_any(c, &["GSL-after-newline", "GSL-consumed-line-end"])
                && names_any(c, &["guardSameLine"])
                && lean_status(a, &c.id) == "error"
        },
        reaches_args,
    );
}

/// `argsFn` without the trailing separator (`ARGS-trailing-sep`: spaces after the last
/// argument are consumed and the list ends).
#[test]
fn args_no_trailing_sep() {
    in_av3b(
        FAULT_ARGS_NO_TRAILING_SEP,
        // Narrowed after the first run (reasons in the progress log): the list must hold an
        // argument (no space at the start), its tail must not fail or stop it (`errorFn`,
        // `chFn ' '`), no pending error, and no newline (the separator's `guardSameLine` ends
        // the list there).
        |c, _| {
            let rest = &c.input[c.start.min(c.input.len())..];
            covers_any(c, &["ARGS-trailing-sep"])
                && !c.pending
                && !names_any(c, &["errorFn", "chFn ' '"])
                && !rest.starts_with(' ')
                && !rest.contains('\n')
        },
        reaches_args,
    );
}

/// `refNameFn` accepting a tab: the direct cases of `refNameFn` whose input has a tab
/// (`RN-stops`: the tab is not consumed).
#[test]
fn ref_name_tab() {
    in_av3b(
        FAULT_REF_NAME_TAB,
        |c, _| names_any(c, &["refNameFn"]) && c.input[c.start.min(c.input.len())..].contains('\t'),
        |c| reaches_links(c) || names_any(c, &["notRefEnd"]),
    );
}

/// `argFn.potentiallyNamed` eating a tab or a newline before `:=` (Lean: `a\t:= b` and
/// `a\n:= b` are the anonymous `a`).
#[test]
fn named_eats_any_ws() {
    in_av3b(
        FAULT_NAMED_EATS_ANY_WS,
        |c, _| {
            c.id.ends_with("-named-tab-before-assign") || c.id.ends_with("-named-nl-before-assign")
        },
        |c| reaches_args(c) || names_any(c, &["potentiallyNamed"]),
    );
}

/// The content of a link read with `inLink := false` (`LK-nested-link` through `linkFn`).
#[test]
fn link_content_not_in_link() {
    in_av3b(
        FAULT_LINK_CONTENT_NOT_IN_LINK,
        // Narrowed after the first run: not with `inLink := true` (the outer link fails first).
        |c, _| {
            covers_any(c, &["LK-nested-link"])
                && names_any(c, &["linkFn"])
                && !c.expr.contains("inLink := true")
        },
        reaches_links,
    );
}

/// `linkTargetFn` keeping the error of `ref <|> url` (`LT-neither`, `LT-neither-eoi`: Lean's
/// expected list is the link target message).
#[test]
fn target_keeps_expected() {
    in_av3b(
        FAULT_TARGET_KEEPS_EXPECTED,
        |c, _| covers_any(c, &["LT-neither", "LT-neither-eoi"]),
        reaches_links,
    );
}

/// An image's alt text running over a newline (`IM-alt-newline`).
#[test]
fn image_alt_crosses_newline() {
    in_av3b(
        FAULT_IMAGE_ALT_CROSSES_NEWLINE,
        |c, _| covers_any(c, &["IM-alt-newline"]),
        reaches_links,
    );
}

/// `footnoteFn` recovering without consuming the newline (`FN-recover-line` with a newline in
/// the input after the start).
#[test]
fn footnote_eol_recovery() {
    in_av3b(
        FAULT_FOOTNOTE_EOL_RECOVERY,
        |c, _| {
            // Narrowed after the first run: not in a link (`notInLink` fails first), not under a
            // doc comment wrapper (the document becomes a `parseFailure` node, which hides the
            // recovery's position).
            covers_any(c, &["FN-recover-line"])
                && c.input[c.start.min(c.input.len())..].contains('\n')
                && !c.expr.contains("inLink := true")
                && !names_any(c, &["docComment", "moduleDoc"])
        },
        reaches_links,
    );
}

/// The closing brace of a role consumed without its atom (`RO-closer-char`).
#[test]
fn role_closer_no_atom() {
    in_av3b(
        FAULT_ROLE_CLOSER_NO_ATOM,
        // Narrowed after the first run: no pending error (the role fails before its closer).
        |c, _| covers_any(c, &["RO-closer-char"]) && !c.pending,
        reaches_links,
    );
}

/// `roleFn.noContent` with two null nodes (`RO-noContent`, `RO-direct-noContent`).
#[test]
fn no_content_two() {
    in_av3b(
        FAULT_NO_CONTENT_TWO,
        |c, _| covers_any(c, &["RO-noContent", "RO-direct-noContent"]),
        reaches_links,
    );
}

/// The author's case of 330 roles without brackets nested in one another (`{r}{r}…`, Lean:
/// `ok`): `roleFn` → `nonBracketed` → `delimitedInlineFn` → `roleFn`, never through `inlineFn`.
const DEEP_NON_BRACKETED: &str = "av3b-deep-role-nb-330-role";

/// The outcome of the case `id` of AV3b, replayed on a thread with `stack` bytes.
fn deep_outcome(id: &'static str, stack: usize, guard_removed: bool) -> Outcome {
    let handle = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let (cases, answers) = fixtures_of(AV3B);
            let case: Vec<NativeCase> = cases.into_iter().filter(|c| c.id == id).collect();
            assert_eq!(case.len(), 1, "{id}");
            let run = || replay(&case, &answers, None);
            let results = if guard_removed {
                with_fault(
                    EngineFault::Native {
                        family: GUARD,
                        fault: REMOVED,
                    },
                    run,
                )
            } else {
                run()
            };
            let mut results = results.unwrap_or_else(|e| panic!("{e}"));
            results.pop().map(|(_, o)| o)
        })
        .unwrap_or_else(|e| panic!("{e}"));
    handle
        .join()
        .unwrap_or_else(|_| panic!("{id}: the replay thread panicked"))
        .unwrap_or_else(|| panic!("{id}: no outcome"))
}

/// Gate G-DEPTH (unit) for the recursion of `roleFn.nonBracketed` (decision N3.5): on a 2 MiB
/// thread the 330-level nesting stops at the named depth limit of the native guard.
#[test]
fn deep_non_bracketed_roles_stop_at_the_guard() {
    let outcome = deep_outcome(DEEP_NON_BRACKETED, 2 << 20, false);
    assert!(
        matches!(&outcome, Outcome::Gap(name, None) if name == "depth limit"),
        "{outcome:?}"
    );
}

/// The planted fault of G-DEPTH (unit): with the guard removed, on a 1 GiB thread (never on a
/// small stack: an overflow would abort the test process), the same case runs through and
/// gives real Lean's answer, without the named gap.
#[test]
fn deep_non_bracketed_roles_without_the_guard() {
    let outcome = deep_outcome(DEEP_NON_BRACKETED, 1 << 30, true);
    assert_eq!(outcome, Outcome::Identical);
}
