//! **The planted faults of the native family `verso`** (gate G-ORC of the W10 native design,
//! decision N2.6; step V1a): each fault is an `EngineFault::Native { family: "verso", fault }`
//! id that `src/native/verso/helpers.rs` asks with `native::faults::active` (the constants
//! `FAULT_*` there), switched on here under the feature `instrument-faults`.
//!
//! For every fault the cases it must break are given **from the author's files and real Lean's
//! answers, not from the code under test** (written 2026-12-08 before the first run; progress
//! log of w10-v1a): the branch labels the author gave the cases (`covers`, whose meaning is in
//! `branches.tsv`), the text of real Lean's error or its status, or the input. Three faults
//! (`check`) break exactly their predicted cases. For the other five (`check_scoped`) the
//! author's labels were too coarse to predict the set exactly: every case that must break by
//! Lean's semantics (the witnesses) breaks, and no case breaks outside the cases whose
//! expression names the faulted function (the scope). With the fault off, no case breaks (the
//! cases that need a later step stay as they are either way).
//!
//! The faults the native design names for the family (`setStartLeading` dropped, the
//! fresh-state rerun on the outer state, a stub failing instead of marking its part) belong to
//! the steps that port those functions (V1c, V2). `setStartLeading` dropped was planted by V1c
//! (`FAULT_SET_START_LEADING_DROPPED`) and is caught since V2 (`documentFn`), as is V1c's
//! `minContentIndent?` fault (through the doc comment wrapper); step V2 planted the rerun on the
//! outer state, the failing stub and one fault per function it ported (`document.rs`,
//! `paragraph.rs`, `stubs.rs`). Step V3a planted one fault per function group it ported
//! (`recovery.rs`, `inline.rs`) and the fault of `earlyStopErrorFn` that V2 could not show
//! ([`faults_v3a`]). Step V3b planted faults in the arguments and in links, footnotes, link
//! targets, images and roles, and the fault of G-DEPTH (unit) for the role recursion that does
//! not pass through `inlineFn` ([`faults_v3b`]).

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "native/verso/faults_v3a.rs"]
mod faults_v3a;
#[path = "native/verso/faults_v3b.rs"]
mod faults_v3b;
#[path = "native/verso/faults_v4.rs"]
mod faults_v4;
#[path = "native/verso/faults_v5.rs"]
mod faults_v5;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;
#[path = "native/verso/later.rs"]
mod later;

use harness::cases::{read_dir, NativeCase, OUT_FILE};
use harness::oracle::{parse_answers, replay, Answers, Outcome};
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::verso::contexts::{
    FAULT_BSF_ALWAYS, FAULT_BTW_IGNORES_RECORD, FAULT_LINEBREAK_NO_NODE,
    FAULT_NOT_IN_LINK_NO_MISSING, FAULT_NOU_EOI_EXPECTS_MSG,
};
use oxilean_syntax::native::verso::doc_start::{
    FAULT_AT_BOL_TAB_IS_SPACE, FAULT_AT_DOC_START_STRICT, FAULT_BOL_THEN_KEEPS_P_ERROR,
    FAULT_MIN_CONTENT_FIRST_LINE, FAULT_SET_START_LEADING_DROPPED,
};
use oxilean_syntax::native::verso::document::{
    FAULT_EARLY_STOP_OUTER_STATE, FAULT_NO_TABS_SILENT, FAULT_VCB_KEEPS_DOC_ERRORS,
};
use oxilean_syntax::native::verso::errors::FAULT_UNTERMINATED_NO_MISSING;
use oxilean_syntax::native::verso::helpers::{
    FAMILY, FAULT_ATOMIC_PRIME_KEEPS_STACK, FAULT_AT_LEAST_NO_RESTORE,
    FAULT_CODE_BOUNDARY_NO_DROP_LAST, FAULT_CONSUMED_ANY_POS, FAULT_DESCRIBE_NEWLINE,
    FAULT_DOC_END_UNICODE_WS, FAULT_IGNORE_NO_SHRINK, FAULT_WS_FALLBACK_NO_EXTEND,
};
use oxilean_syntax::native::verso::lines::{
    FAULT_BLANK_LINE_CONTINUES, FAULT_NON_EMPTY_LINE_NOT_ATOMIC, FAULT_VAL_NO_NODE_ON_ERROR,
};
use oxilean_syntax::native::verso::list_lookahead::{
    FAULT_OLM_BAD_CHAR_AT_CHAR, FAULT_ULM_NO_SPACE_SHRINKS,
};
use oxilean_syntax::native::verso::markers::{
    FAULT_BANG_ERROR_AT_BRACKET, FAULT_BLOCK_START_NO_PAREN, FAULT_MARKER_NO_NODE,
    FAULT_OPENER_NO_SPACE, FAULT_STR_FN_ERROR_AT_MISMATCH,
};
use oxilean_syntax::native::verso::paragraph::{
    FAULT_HEADER_KEEPS_MARKER, FAULT_PARA_NO_GUARD, FAULT_TEXT_LINE_NO_RESTORE,
};
use oxilean_syntax::native::verso::position::{
    FAULT_AFTER_MARKER_SAVES_AFTER_WS, FAULT_CHECK_INDENT_GE_STRICT, FAULT_COLUMN_BYTES,
};
use std::collections::BTreeSet;

/// The cases and real Lean's answers of `verso/AV1a`.
fn fixtures() -> (Vec<NativeCase>, Answers) {
    fixtures_of("AV1a")
}

/// The cases and real Lean's answers of the step directory `step` of `verso`.
fn fixtures_of(step: &str) -> (Vec<NativeCase>, Answers) {
    let dir = common::fixtures_dir()
        .join("native")
        .join("verso")
        .join(step);
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    (cases, answers)
}

/// The ids of the cases that do not give Lean's line.
fn not_identical(cases: &[NativeCase], answers: &Answers) -> BTreeSet<String> {
    let results = replay(cases, answers, None).unwrap_or_else(|e| panic!("{e}"));
    results
        .into_iter()
        .filter(|(_, o)| *o != Outcome::Identical)
        .map(|(c, _)| c.id.clone())
        .collect()
}

/// The decoded error field of Lean's `R` line of `id`.
fn lean_error(answers: &Answers, id: &str) -> String {
    let line = answers.lines.get(id).map(String::as_str).unwrap_or("");
    let field = line.split('\t').nth(5).unwrap_or("");
    let bytes: Vec<u8> = (0..field.len() / 2)
        .filter_map(|i| u8::from_str_radix(field.get(2 * i..2 * i + 2)?, 16).ok())
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The status field (`ok` / `error`) of Lean's `R` line of `id`.
fn lean_status(answers: &Answers, id: &str) -> String {
    let line = answers.lines.get(id).map(String::as_str).unwrap_or("");
    line.split('\t').nth(2).unwrap_or("").to_owned()
}

fn covers_any(case: &NativeCase, labels: &[&str]) -> bool {
    case.covers.iter().any(|l| labels.contains(&l.as_str()))
}

/// The names of the two functions of `atLeastAux`'s loop as cases write them.
const AT_LEAST: &[&str] = &["atLeastFn", "atLeastAux"];

/// The functions ported by V1b that call `atomicFn'` and `atLeastFn` (`Parser.lean:674-686`,
/// `:735-744`, `:829-836`): cases naming them are in the scope of the V1a faults of those two.
const V1B_CALLERS: &[&str] = &[
    "blockOpenerFn",
    "unorderedMarkersFn",
    "numberingFn",
    "skipBlock",
];

/// The text of the error a case with `pending` starts with (the harness's
/// `mkUnexpectedError "pending error"`).
const PENDING_ERROR: &str = "pending error";

/// Whether the case's expression names one of `names`.
fn names_any(case: &NativeCase, names: &[&str]) -> bool {
    names.iter().any(|n| case.expr.contains(n))
}

/// The ids of the cases identical without the fault and not identical with it.
fn broken_by(fault: &'static str, cases: &[NativeCase], answers: &Answers) -> BTreeSet<String> {
    let base = not_identical(cases, answers);
    let with = with_fault(
        EngineFault::Native {
            family: FAMILY,
            fault,
        },
        || not_identical(cases, answers),
    );
    // Since step V2 a fault can keep a run away from a part stub (an earlier decision fails),
    // so a case that ended at a part gap may replay identical under the fault; any other case
    // that gets better is a defect of the fault.
    let better: Vec<&String> = base.difference(&with).collect();
    if !better.is_empty() {
        let gaps = gap_ids(cases, answers);
        let other: Vec<&&String> = better.iter().filter(|id| !gaps.contains(**id)).collect();
        assert!(other.is_empty(), "{fault}: cases got better: {other:?}");
    }
    with.difference(&base).cloned().collect()
}

/// The ids of the cases that end at a named gap.
fn gap_ids(cases: &[NativeCase], answers: &Answers) -> BTreeSet<String> {
    let results = replay(cases, answers, None).unwrap_or_else(|e| panic!("{e}"));
    results
        .into_iter()
        .filter(|(_, o)| matches!(o, Outcome::Gap(..)))
        .map(|(c, _)| c.id.clone())
        .collect()
}

/// The functions of step V2 and the doc comment wrappers: since V2 a case that names one of them
/// reaches the helpers of V1a-V1c through them.
const V2_CALLERS: &[&str] = &[
    "documentFn",
    "blocksFn",
    "blocks1Fn",
    "blockFn",
    "paraFn",
    "headerFn",
    "textLineFn",
    "inlineFn",
    "textFn",
    "earlyStopErrorFn",
    "docComment",
    "moduleDoc",
    "versoCommentBody",
];

/// Runs the fault and checks `witnesses ⊆ broken ⊆ scope`: every case that must break by
/// Lean's semantics breaks, and nothing breaks outside the cases that name the function.
fn check_scoped(
    fault: &'static str,
    witness: impl Fn(&NativeCase, &Answers) -> bool,
    scope: impl Fn(&NativeCase) -> bool,
) {
    check_scoped_in("AV1a", fault, witness, scope);
}

/// [`check_scoped`] on the step directory `step`.
fn check_scoped_in(
    step: &str,
    fault: &'static str,
    witness: impl Fn(&NativeCase, &Answers) -> bool,
    scope: impl Fn(&NativeCase) -> bool,
) {
    let (cases, answers) = fixtures_of(step);
    let base = not_identical(&cases, &answers);
    let witnesses: BTreeSet<String> = cases
        .iter()
        .filter(|c| !base.contains(&c.id) && witness(c, &answers))
        .map(|c| c.id.clone())
        .collect();
    assert!(!witnesses.is_empty(), "{fault}: no witness");
    let in_scope: BTreeSet<String> = cases
        .iter()
        .filter(|c| scope(c))
        .map(|c| c.id.clone())
        .collect();
    let broken = broken_by(fault, &cases, &answers);
    eprintln!(
        "verso/{fault}: {} cases break ({} witnesses, {} in scope)",
        broken.len(),
        witnesses.len(),
        in_scope.len()
    );
    assert_eq!(
        (
            witnesses.difference(&broken).collect::<Vec<_>>(),
            broken.difference(&in_scope).collect::<Vec<_>>()
        ),
        (Vec::new(), Vec::new()),
        "{fault}: (witnesses not broken, broken outside the scope)"
    );
}

/// Runs the fault and checks that exactly `expected` (among the cases identical without it)
/// break.
fn check(fault: &'static str, expected: impl Fn(&NativeCase, &Answers) -> bool) {
    let (cases, answers) = fixtures();
    let base = not_identical(&cases, &answers);
    let expected: BTreeSet<String> = cases
        .iter()
        .filter(|c| !base.contains(&c.id) && expected(c, &answers))
        .map(|c| c.id.clone())
        .collect();
    assert!(!expected.is_empty(), "{fault}: no case to break");
    let with = with_fault(
        EngineFault::Native {
            family: FAMILY,
            fault,
        },
        || not_identical(&cases, &answers),
    );
    let broken: BTreeSet<String> = with.difference(&base).cloned().collect();
    eprintln!("verso/{fault}: {} cases break", broken.len());
    assert_eq!(
        (
            broken.difference(&expected).collect::<Vec<_>>(),
            expected.difference(&broken).collect::<Vec<_>>()
        ),
        (Vec::new(), Vec::new()),
        "{fault}: (broken but not expected, expected but not broken)"
    );
    assert!(base.is_subset(&with), "{fault}: a case got better");
}

/// `describeChar` quoting a newline breaks exactly the cases whose Lean error says
/// `unexpected newline`.
#[test]
fn describe_newline_quoted() {
    check(FAULT_DESCRIBE_NEWLINE, |c, a| {
        lean_error(a, &c.id).contains("unexpected newline")
    });
}

/// `atLeastAux` keeping a failure without progress at `n = 0` breaks every case that names
/// `atLeastFn` / `atLeastAux` and that real Lean answers `ok` (Lean's loop ends without an
/// error only through that restore); no case outside those that name the two functions.
#[test]
fn at_least_no_restore() {
    check_scoped(
        FAULT_AT_LEAST_NO_RESTORE,
        |c, a| names_any(c, AT_LEAST) && lean_status(a, &c.id) == "ok",
        // Since V1b `blockOpenerFn` (its directive and fence alternatives) is ported too; since
        // V4 the code block and directive openers (`v1a-doc-directive`, `v1a-doc-fence`,
        // `v1a-docc-fence`, widened after the first fault run of V4).
        |c| names_any(c, AT_LEAST) || names_any(c, V1B_CALLERS) || names_any(c, V4_CALLERS),
    );
}

/// `atomicFn'` keeping the failed parser's stack breaks every direct case of the porter
/// (`cases-port.tsv`) where real Lean reports an error of `p` itself (with only the pending
/// error, `chFn` succeeded and pushed nothing above the initial size).
#[test]
fn atomic_prime_keeps_stack() {
    check_scoped(
        FAULT_ATOMIC_PRIME_KEEPS_STACK,
        |c, a| {
            c.id.starts_with("v1a-port-atomic-")
                && lean_status(a, &c.id) == "error"
                && lean_error(a, &c.id) != PENDING_ERROR
        },
        // Widened by V3b: `roleFn` and the link parsers call `atomicFn'`.
        |c| names_any(c, &["atomicFn'"]) || names_any(c, V1B_CALLERS) || names_any(c, V3B_CALLERS),
    );
}

/// `wsFallback` recording nothing breaks the cases labelled `WF-extend` that have a token
/// above the base (not `ETA-none`, not `ETA-empty-above`) and where the whitespace parser
/// consumes something (not `ELT-ident`: `identFn` takes the whitespace itself); no case outside
/// those that name `wsFallback` or `withTrailing`.
#[test]
fn ws_fallback_no_extend() {
    check_scoped(
        FAULT_WS_FALLBACK_NO_EXTEND,
        |c, _| {
            covers_any(c, &["WF-extend"])
                && !covers_any(c, &["ETA-none", "ETA-empty-above", "ELT-ident"])
        },
        // Widened by V3b: the arguments and roles call `wsFallback` and `withTrailing`, and the
        // doc wrappers reach them through roles.
        |c| {
            names_any(c, &["wsFallback", "withTrailing"])
                || names_any(c, V3B_CALLERS)
                || names_any(c, V2_CALLERS)
        },
    );
}

/// `consumedLineEnd` without the position test breaks the cases labelled `CLE-stop-not-pos`.
#[test]
fn consumed_line_end_any_pos() {
    check(FAULT_CONSUMED_ANY_POS, |c, _| {
        covers_any(c, &["CLE-stop-not-pos"])
    });
}

/// `docEndWs` with Unicode whitespace breaks the six cases whose input has whitespace that
/// Lean's `Char.isWhitespace` does not count (NBSP, U+3000, VT, FF, NEL, U+2028).
#[test]
fn doc_end_unicode_ws() {
    check(FAULT_DOC_END_UNICODE_WS, |c, _| {
        c.expr.contains("docEndWs")
            && c.input
                .chars()
                .any(|ch| ch.is_whitespace() && !matches!(ch, ' ' | '\t' | '\r' | '\n'))
    });
}

/// `codeBoundarySpacesToWs` keeping the closing space breaks the cases labelled
/// `CB-ok-single` or `CB-ok-multi` that real Lean answers `ok`; no case outside those that name
/// `codeBoundarySpacesToWs`.
#[test]
fn code_boundary_no_drop_last() {
    check_scoped(
        FAULT_CODE_BOUNDARY_NO_DROP_LAST,
        |c, a| covers_any(c, &["CB-ok-single", "CB-ok-multi"]) && lean_status(a, &c.id) == "ok",
        // Since step V3a `codeFn` calls it, so every case that reaches inline code is in the
        // scope (widened after the first fault run of V3a: `v1a-doc-code-*`).
        |c| names_any(c, &["codeBoundarySpacesToWs"]) || reaches_inline_code(c),
    );
}

/// `ignoreFn` keeping what `p` pushed breaks the cases labelled `IG-ok`, `IG-err` or
/// `IG-below` and not `IG-nothing`, except where real Lean reports only the pending error
/// (`chFn` succeeded and pushed nothing); no case outside those that name `ignoreFn`.
#[test]
fn ignore_no_shrink() {
    check_scoped(
        FAULT_IGNORE_NO_SHRINK,
        |c, a| {
            covers_any(c, &["IG-ok", "IG-err", "IG-below"])
                && !covers_any(c, &["IG-nothing"])
                && lean_error(a, &c.id) != PENDING_ERROR
        },
        // Since step V3a the recovery helpers call it (widened after the first fault run of
        // V3a: the `recoverBlockAtErrPos` cases `v1a-cb-*`, `v1a-ule-*`, `v1a-wf-*`, `v1a-wt-*`).
        // Since step V5 `metadataBlockFn` calls it too (`opener` and `closer`,
        // `Lean/DocString/Parser.lean:1588, 1594`): the document with a metadata block
        // `v1a-doc-metadata` replays identical and breaks (first fault run of V5).
        |c| {
            names_any(c, &["ignoreFn", "recover"])
                || (names_any(c, &["documentFn"]) && c.input.contains("%%%"))
        },
    );
}

/// The callers through which a case reaches the inline elements ported by step V3a (`emphFn`,
/// `boldFn`, `codeFn`, `mathFn` through `delimitedInlineFn` and every V2 caller of it).
/// The functions ported by V3b (`src/native/verso/{args,links}.rs`): cases naming them reach
/// the helpers of V1a-V3a through them.
const V3B_CALLERS: &[&str] = &[
    "roleFn",
    "linkFn",
    "footnoteFn",
    "imageFn",
    "linkTargetFn",
    "argFn",
    "argsFn",
    "nameAndArgsFn",
];

/// The functions ported by V4 (`src/native/verso/{blocks,code_directive}.rs`) and the callers
/// through which every block reaches them (`blockFn`, `blocksFn`, `documentFn`, the doc comment
/// wrappers): since V4 a case naming one of them reaches the helpers of V1a-V3b through the
/// lists, description lists, block quotes, code blocks and directives.
const V4_CALLERS: &[&str] = &[
    "unorderedListFn",
    "orderedListFn",
    "definitionListFn",
    "codeBlockFn",
    "directiveFn",
    "blockquoteFn",
    "listItemFn",
    "descItemFn",
    "blockFn",
    "blocksFn",
    "blocks1Fn",
    "documentFn",
    "docComment",
    "moduleDoc",
];

const V3A_INLINE: &[&str] = &[
    "emphFn",
    "boldFn",
    "codeFn",
    "mathFn",
    "delimitedInlineFn",
    "noSpaceBefore",
    "contentAndCloser",
];

/// Whether a case can reach the inline elements of step V3a.
fn reaches_inline_code(c: &NativeCase) -> bool {
    names_any(c, V3A_INLINE) || names_any(c, V2_CALLERS)
}

/// The list of later cases is the one the family test pins (a sanity check that both files
/// read the same fixtures).
#[test]
fn later_list_is_known() {
    assert_eq!(later::LATER.len(), 0);
    assert_eq!(later::later_av1b().len(), 0);
    assert_eq!(later::later_av1c().len(), 0);
    // 11: `av2-vcb-top-emptynull` (`nullKind`) replays since the rest of the Verso merge.
    assert_eq!(later::later_av2().len(), 11);
    assert_eq!(later::later_av3a().len(), 3);
    assert_eq!(later::later_av3b().len(), 57);
    assert_eq!(later::later_av4().len(), 89);
    assert_eq!(later::later_av5().len(), 0);
}

// Step V1b: the faults of `src/native/verso/{position,errors,markers,lines}.rs`, each checked on
// the cases of the author step AV1b as witnesses ⊆ broken ⊆ scope (expectations written
// 2026-12-08 13:28 in the progress log of w10-v1b, before the first run).

/// `check_scoped_in("AV1b", …)`.
fn check_v1b(
    fault: &'static str,
    witness: impl Fn(&NativeCase, &Answers) -> bool,
    scope: impl Fn(&NativeCase) -> bool,
) {
    check_scoped_in("AV1b", fault, witness, scope);
}

/// The input from the case's start position on (empty when the start is no character
/// boundary of the input or lies past it).
fn rest_of_input(case: &NativeCase) -> &str {
    case.input.get(case.start..).unwrap_or("")
}

/// `unterminatedAtEnd` without its `missing`: every case at the end of the input breaks.
#[test]
fn unterminated_no_missing() {
    check_v1b(
        FAULT_UNTERMINATED_NO_MISSING,
        // An `orelseFn` around it shrinks the stack before its second alternative, so the
        // `missing` is gone either way (`v1b-uae-recover-orelse`, found at the first run).
        // Since V4 a directive's `recoverHereWith #[.missing]` replaces what the closer pushed
        // after `unterminatedDelimiterAtEnd`, so the directive answers the same without that
        // `missing` (`v1b-caller-directive`, `v1b-caller-directive-line2`; narrowed after the
        // first fault run of V4).
        |c, _| {
            covers_any(c, &["UAE-end"])
                && !c.expr.starts_with("orelseFn")
                && !names_any(c, &["directiveFn"])
        },
        // Since step V3a `emphLike` calls it (widened after the first fault run of V3a:
        // `v1b-caller-*`, `v1b-doc-*`, `v1b-wsp-emph-unterminated`).
        |c| {
            names_any(c, &["unterminatedAtEnd", "unterminatedDelimiterAtEnd"])
                || reaches_inline_code(c)
        },
    );
}

/// `atBlockStart` without `)` after digits: the accepted `1)` lines break.
#[test]
fn block_start_no_paren() {
    check_v1b(
        FAULT_BLOCK_START_NO_PAREN,
        // The `)` must lie before the start: one AT `s.pos` is taken, but the scan ends there
        // either way (`v1b-abs-num-bounded-pos-paren-next`, found at the first run).
        |c, a| {
            covers_any(c, &["ABS-digit-paren"])
                && lean_status(a, &c.id) == "ok"
                && c.input.get(..c.start).unwrap_or("").contains(')')
        },
        |c| names_any(c, &["onlyBlockOpeners"]),
    );
}

/// `strFn` reporting at the mismatch: the failures after progress break.
#[test]
fn str_fn_error_at_mismatch() {
    check_v1b(
        FAULT_STR_FN_ERROR_AT_MISMATCH,
        |c, _| covers_any(c, &["STR-fail-later"]),
        |c| names_any(c, &["strFn", "blockOpenerFn", "blockTailWs", "linebreakFn"]),
    );
}

/// `inlineTextCharFn` reporting `![` at the bracket.
#[test]
fn bang_error_at_bracket() {
    check_v1b(
        FAULT_BANG_ERROR_AT_BRACKET,
        |c, _| covers_any(c, &["ITC-bang-bracket"]),
        // Widened by V3b: the doc cases with `![` reach the text reader once `imageFn` fails
        // there instead of stopping at its stub.
        |c| names_any(c, &["inlineTextCharFn"]) || names_any(c, V2_CALLERS),
    );
}

/// The list markers without their `listMarker` node: every accepted marker breaks.
#[test]
fn marker_no_node() {
    check_v1b(
        FAULT_MARKER_NO_NODE,
        |c, a| {
            covers_any(
                c,
                &[
                    "ULM-asterisk",
                    "ULM-dash",
                    "ULM-plus",
                    "OLM-numdot",
                    "OLM-paren",
                ],
            ) && lean_status(a, &c.id) == "ok"
        },
        // Since V4 the list items build the markers (`v1b-doc-*`; widened after the first fault
        // run of V4).
        |c| {
            names_any(
                c,
                &[
                    "ListMarker",
                    "MarkersFn",
                    "numberingFn",
                    "blockOpenerFn",
                    "blockTailWs",
                    "linebreakFn",
                ],
            ) || names_any(c, V4_CALLERS)
        },
    );
}

/// `blockOpenerFn` taking `-`, `*` or `+` without the space: the inputs where the marker is
/// followed by anything but a space (or nothing) and Lean fails break.
#[test]
fn opener_no_space() {
    check_v1b(
        FAULT_OPENER_NO_SPACE,
        |c, a| {
            let rest = rest_of_input(c).trim_start_matches(' ');
            let mut chars = rest.chars();
            c.expr == "Lean.Doc.Parser.blockOpenerFn"
                && lean_status(a, &c.id) == "error"
                && matches!(chars.next(), Some('-' | '*' | '+'))
                && chars.next() != Some(' ')
                && !c.pending
        },
        |c| {
            names_any(c, &["blockOpenerFn", "blockTailWs", "linebreakFn"])
                || names_any(c, V2_CALLERS)
        },
    );
}

/// `afterMarker` saving the position after the whitespace: `checkIndentEq` then passes where
/// Lean fails with `at column`.
#[test]
fn after_marker_saves_after_ws() {
    check_v1b(
        FAULT_AFTER_MARKER_SAVES_AFTER_WS,
        |c, a| {
            covers_any(c, &["AM-ok"])
                && names_any(c, &["checkIndentEq"])
                && lean_error(a, &c.id).contains("at column")
        },
        // Since V4 the list items, description items and block quotes call `afterMarker`
        // (`v1b-doc-*`, `v1b-wph-in-*`, `v1b-wnp-via-blocks-2`; widened after the first fault
        // run of V4).
        |c| names_any(c, &["afterMarker"]) || names_any(c, V4_CALLERS),
    );
}

/// The column counted in bytes: a failing `checkIndent` after a multi-byte character on the
/// line passes.
#[test]
fn column_bytes() {
    check_v1b(
        FAULT_COLUMN_BYTES,
        |c, a| {
            let prefix = c.input.get(..c.start).unwrap_or("");
            let line = prefix.rsplit('\n').next().unwrap_or("");
            covers_any(c, &["CI-fail"])
                && lean_status(a, &c.id) == "error"
                && !line.is_ascii()
                && !c.pending
        },
        |c| names_any(c, &["checkIndent"]),
    );
}

/// `checkIndentGe` requiring a greater column: at the saved position itself it fails.
#[test]
fn check_indent_ge_strict() {
    check_v1b(
        FAULT_CHECK_INDENT_GE_STRICT,
        |c, a| {
            c.expr.contains(
                "withPositionHere : ParserFn → ParserFn) \
                 ((_private.Lean.DocString.Parser.0.Lean.Doc.Parser.checkIndentGe",
            ) && lean_status(a, &c.id) == "ok"
        },
        // Since V4 the code blocks, description bodies and list lookaheads of the block parsers
        // call it (`v1b-caller-codeblock*`, `v1b-doc-*`; widened after the first fault run of
        // V4).
        |c| names_any(c, &["checkIndentGe"]) || names_any(c, V4_CALLERS),
    );
}

/// `lineContinues` taking a blank line as a continuation: `blockTailWs true` before a blank
/// line consumes nothing.
#[test]
fn blank_line_continues() {
    check_v1b(
        FAULT_BLANK_LINE_CONTINUES,
        |c, _| {
            let rest = rest_of_input(c);
            c.expr.contains("blockTailWs : Bool → ParserFn) true")
                && rest
                    .strip_prefix('\n')
                    .map(|r| r.trim_start_matches(' ').starts_with('\n'))
                    .unwrap_or(false)
                && !c.pending
        },
        |c| names_any(c, &["blockTailWs", "linebreakFn"]) || names_any(c, V2_CALLERS),
    );
}

/// `valFn` without its node over a failed string.
#[test]
fn val_no_node_on_error() {
    check_v1b(
        FAULT_VAL_NO_NODE_ON_ERROR,
        |c, a| {
            covers_any(c, &["VF-str-error", "VF-str-multiline"]) && lean_status(a, &c.id) == "error"
        },
        // Widened by V3b: the doc cases reach `valFn` through the arguments of a role.
        |c| names_any(c, &["valFn"]) || names_any(c, V3B_CALLERS) || names_any(c, V2_CALLERS),
    );
}

/// `skipBlock.nonEmptyLine` without `atomicFn'`: a block that stops at a blank line fails.
#[test]
fn non_empty_line_not_atomic() {
    check_v1b(
        FAULT_NON_EMPTY_LINE_NOT_ATOMIC,
        |c, _| names_any(c, &["skipBlock :"]) && covers_any(c, &["SB-stop-blank"]) && !c.pending,
        |c| names_any(c, &["skipBlock"]),
    );
}

// Step V1c: the faults of `src/native/verso/{contexts,doc_start,list_lookahead}.rs`, each
// checked on the cases of the author step AV1c as witnesses ⊆ broken ⊆ scope (expectations
// written 2026-12-08 in the progress log of w10-v1c, before the first fault run), from the
// author's labels, real Lean's answers and the inputs.

/// `check_scoped_in("AV1c", …)`.
fn check_v1c(
    fault: &'static str,
    witness: impl Fn(&NativeCase, &Answers) -> bool,
    scope: impl Fn(&NativeCase) -> bool,
) {
    check_scoped_in("AV1c", fault, witness, scope);
}

/// The input with `\r\n` normalized to `\n` (the text the start position and Lean's answers
/// refer to, the author's README).
fn normalized(case: &NativeCase) -> String {
    case.input.replace("\r\n", "\n")
}

/// The part of the start position's line before it, in the normalized input (`None` when the
/// start is no character boundary or lies past the end).
fn line_prefix(case: &NativeCase) -> Option<String> {
    let text = normalized(case);
    let before = text.get(..case.start)?;
    Some(before.rsplit('\n').next().unwrap_or("").to_owned())
}

/// The `docStartPosition := ⟨line, column⟩` the case writes, if any.
fn doc_start_position(case: &NativeCase) -> Option<(usize, usize)> {
    let rest = case.expr.split("docStartPosition := ⟨").nth(1)?;
    let inner = rest.split('⟩').next()?;
    let mut parts = inner.split(',').map(|p| p.trim().parse::<usize>());
    match (parts.next(), parts.next()) {
        (Some(Ok(l)), Some(Ok(c))) => Some((l, c)),
        _ => None,
    }
}

/// The bol functions as cases write them.
const BOL_FNS: &[&str] = &["Parser.bol :", "Parser.bolThen :"];

/// Whether the case runs the function as the first alternative of `orelseFn`: a failure there
/// without progress is undone with the stack (`orelseFnCore` shrinks the stack before running
/// the second alternative), so a difference in what the failure pushed does not show.
fn under_orelse(case: &NativeCase) -> bool {
    case.expr.starts_with("orelseFn ")
}

/// `linebreakFn` without its node: every case with `allowNewlines` loses the
/// `Inline.linebreak` node (or the `missing` it becomes over an error), unless an `orelseFn`
/// undoes the failure (witnesses narrowed after the first fault run, reason in the progress
/// log: `v1c-lb-orelse`).
#[test]
fn linebreak_no_node() {
    check_v1c(
        FAULT_LINEBREAK_NO_NODE,
        |c, _| covers_any(c, &["LBF-allow"]) && !under_orelse(c),
        // Since step V3a the content of an emphasis reaches it (widened after the first fault
        // run of V3a: `v1c-inner-*-emph-bold-nl`).
        |c| names_any(c, &["linebreakFn"]) || reaches_inline_code(c),
    );
}

/// `notInLink` without its `missing`: every case in a link has one `missing` less, unless an
/// `orelseFn` undoes the failure (narrowed after the first fault run: `v1c-nil-orelse`).
#[test]
fn not_in_link_no_missing() {
    check_v1c(
        FAULT_NOT_IN_LINK_NO_MISSING,
        |c, _| covers_any(c, &["NIL-in-link"]) && !under_orelse(c),
        |c| names_any(c, &["notInLink"]),
    );
}

/// `newlineOrUnexpected` expecting its message at the end of the input: the end-of-input
/// cases with a non-empty message print an expected list Lean does not.
#[test]
fn nou_eoi_expects_msg() {
    check_v1c(
        FAULT_NOU_EOI_EXPECTS_MSG,
        |c, _| covers_any(c, &["NOU-eoi"]) && !c.expr.ends_with("\"\""),
        |c| names_any(c, &["newlineOrUnexpected"]),
    );
}

/// `blockTrailingWs` ignoring `recordTrailing`: a recording case before a space or newline
/// consumes nothing.
#[test]
fn btw_ignores_record() {
    check_v1c(
        FAULT_BTW_IGNORES_RECORD,
        |c, _| {
            covers_any(c, &["BTW-record"])
                && !c.pending
                && c.ctx.end.is_none()
                && line_prefix(c).is_some()
                && matches!(
                    normalized(c).get(c.start..).and_then(|r| r.chars().next()),
                    Some(' ' | '\n')
                )
        },
        |c| names_any(c, &["blockTrailingWs"]),
    );
}

/// `blockSepFallback` running its fallback without a recovered error: after `chFn 'a'`, a
/// space or newline is consumed where Lean consumes nothing.
#[test]
fn bsf_always() {
    check_v1c(
        FAULT_BSF_ALWAYS,
        |c, _| {
            let text = normalized(c);
            let rest = text.get(c.start..).unwrap_or("");
            covers_any(c, &["BSF-none"])
                && !c.pending
                && c.expr.starts_with("andthenFn (chFn 'a' false)")
                && rest.starts_with('a')
                && matches!(rest[1..].chars().next(), Some(' ' | '\n'))
        },
        |c| names_any(c, &["blockSepFallback"]),
    );
}

/// `atDocStart` with a strict column test: a position at `docStartPosition`'s column that is
/// at the beginning of a line only through `atDocStart` fails.
#[test]
fn at_doc_start_strict() {
    check_v1c(
        FAULT_AT_DOC_START_STRICT,
        |c, _| {
            let Some((line, column)) = doc_start_position(c) else {
                return false;
            };
            let Some(prefix) = line_prefix(c) else {
                return false;
            };
            let text = normalized(c);
            let this_line = text.get(..c.start).map(|b| b.matches('\n').count() + 1);
            covers_any(c, &["ADS-line-col-ok"])
                && covers_any(c, &["ABA-docstart"])
                && names_any(c, BOL_FNS)
                && !c.pending
                && this_line == Some(line)
                && prefix.chars().count() == column
        },
        // Since V2 the doc comment wrapper reaches `atDocStart` through `headerFn` (`bol`,
        // `atBaseColumn`) with the document start of `BlockCtxt.forDocString`.
        |c| names_any(c, BOL_FNS) || reaches_wrapper(c),
    );
}

/// `atBolAt` taking a tab for a space: a position after spaces and at least one tab that Lean
/// rejects is accepted.
#[test]
fn at_bol_tab_is_space() {
    check_v1c(
        FAULT_AT_BOL_TAB_IS_SPACE,
        |c, a| {
            let Some(prefix) = line_prefix(c) else {
                return false;
            };
            names_any(c, &["Parser.bol :"])
                && !c.pending
                && prefix.contains('\t')
                && prefix.chars().all(|ch| ch == ' ' || ch == '\t')
                && lean_status(a, &c.id) == "error"
        },
        |c| names_any(c, BOL_FNS),
    );
}

/// `bolThen` keeping the error of `p`: every case where `p` fails at the beginning of a line
/// loses the `description` and its `missing`.
#[test]
fn bol_then_keeps_p_error() {
    check_v1c(
        FAULT_BOL_THEN_KEEPS_P_ERROR,
        |c, _| covers_any(c, &["BT-p-fail"]) && !c.pending,
        // Since V4 `closeDelimiter` calls it (`v1c-ssl-err-start-directive-unterminated`;
        // widened after the first fault run of V4).
        |c| names_any(c, &["Parser.bolThen :"]) || names_any(c, V4_CALLERS),
    );
}

/// The ids of the cases that do not give Lean's line through the list functions (until step V4
/// a stand-in `probe`, the lookahead over a parameter that marked the gap of the list items;
/// since V4 the ported `unorderedListFn` and `orderedListFn`).
fn not_identical_probe(cases: &[NativeCase], answers: &Answers) -> BTreeSet<String> {
    let results = replay(cases, answers, None).unwrap_or_else(|e| panic!("{e}"));
    results
        .into_iter()
        .filter(|(_, o)| *o != Outcome::Identical)
        .map(|(c, _)| c.id.clone())
        .collect()
}

/// A lookahead fault through the list functions: the witnesses (identical with the fault off)
/// all break, and nothing breaks outside the cases of the two list functions.
fn check_probe(fault: &'static str, witness: impl Fn(&NativeCase, &Answers) -> bool) {
    let (cases, answers) = fixtures_of("AV1c");
    let cases: Vec<NativeCase> = cases
        .into_iter()
        .filter(|c| c.expr.contains("orderedListFn"))
        .collect();
    let base = not_identical_probe(&cases, &answers);
    let with = with_fault(
        EngineFault::Native {
            family: FAMILY,
            fault,
        },
        || not_identical_probe(&cases, &answers),
    );
    let witnesses: BTreeSet<String> = cases
        .iter()
        .filter(|c| !base.contains(&c.id) && witness(c, &answers))
        .map(|c| c.id.clone())
        .collect();
    assert!(!witnesses.is_empty(), "{fault}: no witness");
    let broken: BTreeSet<String> = with.difference(&base).cloned().collect();
    eprintln!(
        "verso/{fault}: {} cases break ({} witnesses)",
        broken.len(),
        witnesses.len()
    );
    assert_eq!(
        witnesses.difference(&broken).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{fault}: witnesses not broken"
    );
}

/// `lookaheadUnorderedListMarker` shrinking the stack when no space follows the marker: the
/// `missing` of `chFn ' ' <|> chFn '\n'` is gone, so `nodeFn Block.ul` pushes a bare `missing`
/// instead of the node over it (a pending error fails the opener check first).
#[test]
fn ulm_no_space_shrinks() {
    check_probe(FAULT_ULM_NO_SPACE_SHRINKS, |c, _| {
        covers_any(c, &["ULM-no-space"]) && !c.pending
    });
}

/// `lookaheadOrderedListMarker` reporting a bad character after the digits at that character:
/// the error position moves from the start to the character.
#[test]
fn olm_bad_char_at_char() {
    check_probe(FAULT_OLM_BAD_CHAR_AT_CHAR, |c, _| {
        covers_any(c, &["OLM-bad-char"]) && !c.pending
    });
}

/// The decoded tree field of Lean's `R` line of `id`.
fn lean_tree(answers: &Answers, id: &str) -> String {
    let line = answers.lines.get(id).map(String::as_str).unwrap_or("");
    let field = line.split('\t').nth(6).unwrap_or("");
    let bytes: Vec<u8> = (0..field.len() / 2)
        .filter_map(|i| u8::from_str_radix(field.get(2 * i..2 * i + 2)?, 16).ok())
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Whether a case's expression names one of the doc comment wrappers or `documentFn`, the only
/// callers of `setStartLeading` (`Parser.lean:2159`) and `BlockCtxt.forDocString`
/// (`Term.lean:88`).
fn reaches_document(c: &NativeCase) -> bool {
    names_any(
        c,
        &["documentFn", "docComment", "moduleDoc", "versoCommentBody"],
    )
}

/// Whether a case's expression names one of the doc comment wrappers.
fn reaches_wrapper(c: &NativeCase) -> bool {
    names_any(c, &["docComment", "moduleDoc", "versoCommentBody"])
}

/// The scope of the faults of the block and text-line functions of V2: every case whose head is
/// not one of the inline functions (`textFn`, `inlineFn`, `delimitedInlineFn`), which call none
/// of them.
fn reaches_blocks(c: &NativeCase) -> bool {
    ![
        "Lean.Doc.Parser.textFn",
        "Lean.Doc.Parser.inlineFn",
        "Lean.Doc.Parser.delimitedInlineFn",
    ]
    .iter()
    .any(|h| c.expr.starts_with(h))
}

/// The ids of the cases of AV1c pinned to a later step.
fn pinned_av1c() -> BTreeSet<String> {
    later::later_av1c()
        .into_iter()
        .map(|(id, _, _)| id.to_owned())
        .collect()
}

/// Whether the first leaf of real Lean's answer has a leading substring that starts before the
/// token (the leaves field `o<leading start>-<pos>-…`): what `setStartLeading` makes observable.
fn leading_before_token(answers: &Answers, id: &str) -> bool {
    let line = answers.lines.get(id).map(String::as_str).unwrap_or("");
    let field = line.split('\t').nth(7).unwrap_or("");
    let bytes: Vec<u8> = (0..field.len() / 2)
        .filter_map(|i| u8::from_str_radix(field.get(2 * i..2 * i + 2)?, 16).ok())
        .collect();
    let leaves = String::from_utf8_lossy(&bytes).into_owned();
    let first = leaves.split_whitespace().next().unwrap_or("");
    let mut nums = first.trim_start_matches('o').split('-');
    matches!((nums.next(), nums.next()), (Some(a), Some(b)) if a != b)
}

/// `setStartLeading` dropped (the fault the design names for Verso, N7 G-ORC; planted by V1c,
/// caught from V2 on): the documents that start before whitespace lose the leading of their
/// first token (AV2: `DOC-leading-set`).
#[test]
fn set_start_leading_dropped_av2() {
    check_scoped_in(
        "AV2",
        FAULT_SET_START_LEADING_DROPPED,
        |c, a| covers_any(c, &["DOC-leading-set"]) && leading_before_token(a, &c.id),
        reaches_document,
    );
}

/// The same fault on the cases of AV1c that V1c labelled for it (`SSL-original`) and that
/// replay since V2.
#[test]
fn set_start_leading_dropped_av1c() {
    let pinned = pinned_av1c();
    check_scoped_in(
        "AV1c",
        FAULT_SET_START_LEADING_DROPPED,
        move |c, a| {
            covers_any(c, &["SSL-original"])
                && !pinned.contains(&c.id)
                && leading_before_token(a, &c.id)
        },
        reaches_document,
    );
}

/// `minContentIndent?` counting the first line (planted by V1c, caught from V2 on through the
/// doc comment wrapper, `Term.lean:88`): the cases of AV1c labelled `MCI-min` or
/// `DSB-content-some` that replay since V2.
#[test]
fn min_content_first_line() {
    // The labels of V1c name the branch, not an observable difference: the first line
    // changes the base column only where it is the least indented content line, which no label
    // says. So: everything that breaks is in the scope, and labelled cases are among it.
    let pinned = pinned_av1c();
    let (cases, answers) = fixtures_of("AV1c");
    let broken = broken_by(FAULT_MIN_CONTENT_FIRST_LINE, &cases, &answers);
    let labelled: BTreeSet<String> = cases
        .iter()
        .filter(|c| covers_any(c, &["MCI-min", "DSB-content-some"]) && !pinned.contains(&c.id))
        .map(|c| c.id.clone())
        .collect();
    let in_scope: BTreeSet<String> = cases
        .iter()
        .filter(|c| reaches_wrapper(c))
        .map(|c| c.id.clone())
        .collect();
    eprintln!(
        "verso/{FAULT_MIN_CONTENT_FIRST_LINE}: {} break, {} of them labelled",
        broken.len(),
        broken.intersection(&labelled).count()
    );
    assert!(
        broken.intersection(&labelled).count() > 0,
        "no labelled case breaks"
    );
    assert!(broken.is_subset(&in_scope), "broken outside the scope");
}

/// `earlyStopErrorFn` rerunning `blockFn` on the outer state (the fault the design names, N7
/// G-ORC, N3.2): the stack of the stopped document changes (`ES-block-error`, `ES-error-set`
/// through `documentFn` or `earlyStopErrorFn` directly; through the wrapper the stack is
/// restored by the `parseFailure` rewrite).
#[test]
fn early_stop_outer_state() {
    check_scoped_in(
        "AV2",
        FAULT_EARLY_STOP_OUTER_STATE,
        |c, _| {
            covers_any(c, &["ES-block-error", "ES-error-set"])
                && !reaches_wrapper(c)
                && !rest_of_input(c).contains('\t')
        },
        |c| {
            names_any(
                c,
                &["documentFn", "earlyStopErrorFn", "docComment", "moduleDoc"],
            )
        },
    );
}

/// `textLineFn` not restoring after a later inline that fails without consuming
/// (`TL-rec-error-restore`).
#[test]
fn text_line_no_restore() {
    check_scoped_in(
        "AV2",
        FAULT_TEXT_LINE_NO_RESTORE,
        |c, _| covers_any(c, &["TL-rec-error-restore"]),
        reaches_blocks,
    );
}

/// `paraFn` without `guardContent` (`PARA-guard-blank`).
#[test]
fn para_no_guard() {
    check_scoped_in(
        "AV2",
        FAULT_PARA_NO_GUARD,
        |c, _| covers_any(c, &["PARA-guard-blank"]),
        reaches_blocks,
    );
}

/// `headerFn.checkNonIndented` keeping the marker on the stack (`HDR-indent-err`).
#[test]
fn header_keeps_marker() {
    check_scoped_in(
        "AV2",
        FAULT_HEADER_KEEPS_MARKER,
        |c, a| {
            covers_any(c, &["HDR-indent-err"])
                && lean_error(a, &c.id).contains("(header) to start at column")
        },
        reaches_blocks,
    );
}

/// `blockFn.noTabs` recording no recovered error (`BLK-notabs-tab`).
#[test]
fn no_tabs_silent() {
    check_scoped_in(
        "AV2",
        FAULT_NO_TABS_SILENT,
        |c, _| covers_any(c, &["BLK-notabs-tab"]),
        reaches_blocks,
    );
}

/// `versoCommentBodyFn` keeping the document's recovered errors instead of the initial ones: a
/// tab where a block starts (`BLK-notabs-tab`) inside a doc comment.
#[test]
fn vcb_keeps_doc_errors() {
    check_scoped_in(
        "AV2",
        FAULT_VCB_KEEPS_DOC_ERRORS,
        |c, a| {
            let body = rest_of_input(c);
            let tab_block = body
                .split("\n\n")
                .skip(1)
                .any(|r| r.trim_start_matches(' ').starts_with('\t'));
            reaches_wrapper(c) && tab_block && lean_tree(a, &c.id).contains("parseFailure")
        },
        reaches_wrapper,
    );
}
