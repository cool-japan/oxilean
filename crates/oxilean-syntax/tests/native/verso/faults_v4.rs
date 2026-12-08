//! **The planted faults of step V4** (gate G-ORC; a module of `tests/native_verso_faults.rs`):
//! one fault or more per ported function of `src/native/verso/{blocks,code_directive}.rs`, and
//! the native depth guard of the block nesting through lists (gate G-DEPTH, unit).
//!
//! The witnesses are written from the author's labels (`branches.tsv` of AV4), real Lean's
//! answers and the inputs, before the first run (2026-12-08, progress log of w10-v4); each test
//! checks `witnesses ⊆ broken ⊆ scope` ([`super::check_scoped_in`]). Every case of AV4 reaches a
//! function of the step (directly or through `blockFn`, `blocksFn`, `documentFn` and the doc
//! comment wrappers), so the scope is the step directory.

use super::harness::oracle::{replay, Outcome};
use super::{covers_any, fixtures_of, lean_status, names_any, Answers, NativeCase};
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::faults::{GUARD, REMOVED};
use oxilean_syntax::native::verso::blocks::{
    FAULT_COLON_NO_SPACE, FAULT_DEDENT_OFF_BY_ONE, FAULT_DESC_BODY_NO_RECOVER, FAULT_DL_NO_SPACE,
    FAULT_MARKER_NO_LOOKAHEAD, FAULT_OL_NO_POSITION, FAULT_QUOTE_NO_FALLBACK, FAULT_UL_NO_POSITION,
    FAULT_UNINDENT_NO_SKIP,
};
use oxilean_syntax::native::verso::code_directive::{
    FAULT_BLANK_NO_EAT_INDENT, FAULT_CLOSE_DELIM_NO_INDENT, FAULT_CLOSE_FENCE_EXTRA_OK,
    FAULT_CODE_FROM_WIDTH_THREE, FAULT_CODE_NO_UNINDENT, FAULT_DELIMITER_MISSING_RUNS,
    FAULT_DIRECTIVE_MAX_NOT_SET, FAULT_GUARD_LE,
};

/// The step directory of the author of V4.
const AV4: &str = "AV4";

fn in_av4(fault: &'static str, witness: impl Fn(&NativeCase, &Answers) -> bool) {
    super::check_scoped_in(AV4, fault, witness, |_| true);
}

/// Real Lean's recovered errors of the case `id` (the decoded field of its `R` line; empty
/// without one).
fn lean_recovered(answers: &Answers, id: &str) -> String {
    let line = answers.lines.get(id).map(String::as_str).unwrap_or("");
    let field = line.split('\t').nth(8).unwrap_or("");
    let bytes: Vec<u8> = (0..field.len() / 2)
        .filter_map(|i| u8::from_str_radix(field.get(2 * i..2 * i + 2)?, 16).ok())
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Real Lean's final position of the case `id` and the position of its first recovered error.
fn lean_positions(answers: &Answers, id: &str) -> (String, String) {
    let line = answers.lines.get(id).map(String::as_str).unwrap_or("");
    let pos = line.split('\t').nth(3).unwrap_or("").to_owned();
    let rec = lean_recovered(answers, id);
    (pos, rec.split('|').next().unwrap_or("").to_owned())
}

/// The last argument of a case expression read as a number (`… 3`).
fn last_nat(c: &NativeCase) -> Option<usize> {
    c.expr.split_whitespace().last()?.parse().ok()
}

/// No `saved=` and no `end=` in the case's context.
fn plain_ctx(c: &NativeCase) -> bool {
    c.ctx.saved.is_none() && c.ctx.end.is_none()
}

/// A case of `label` that names `function`.
fn labelled(c: &NativeCase, label: &str, function: &str) -> bool {
    covers_any(c, &[label]) && names_any(c, &[function])
}

/// `skipUntilDedent` one column stricter: a line indented by exactly `indent` (≥ 1) spaces is no
/// longer skipped (`SUD-line-ok` with an indentation of 1 or more). Narrowed after the first
/// run: the second line must have exactly `indent` spaces before a character that is no space
/// (`av4-sud-1-ind` has two spaces, more than both limits).
#[test]
fn dedent_off_by_one() {
    in_av4(FAULT_DEDENT_OFF_BY_ONE, |c, _| {
        let Some(indent) = last_nat(c) else {
            return false;
        };
        let second = c.input.split('\n').nth(1).unwrap_or("");
        let spaces = second.len() - second.trim_start_matches(' ').len();
        labelled(c, "SUD-line-ok", "skipUntilDedent")
            && indent >= 1
            && c.start == 0
            && spaces == indent
            && second.len() > spaces
    });
}

/// `recoverUnindent` without the skip: the recovered position stays where `p` failed
/// (`RU-recover`).
#[test]
fn unindent_no_skip() {
    // Narrowed after the first run: the label is intent on cases where `p` succeeds or
    // `finish` fails; the witnesses are the cases where Lean recovered an error.
    // Second run: and the skip moved the position (not at the end of the input,
    // `av4-ru-*-fail-eoi*`).
    in_av4(FAULT_UNINDENT_NO_SKIP, |c, a| {
        let (pos, err_pos) = lean_positions(a, &c.id);
        labelled(c, "RU-recover", "recoverUnindent")
            && !lean_recovered(a, &c.id).is_empty()
            && pos != err_pos
    });
}

/// `listItemFn.marker` without its lookahead: a marker followed by another character succeeds
/// (`LI-lookahead-fail`, direct calls of the marker that Lean answers with an error).
#[test]
fn marker_no_lookahead() {
    // Rewritten after the first run (no witness: the label is on the list functions, where
    // the list lookahead decides first): the direct marker cases whose marker is followed by a
    // character other than a space or a newline (`-a`, `1.a`, `-\ta`, `-\ra`).
    // Second run: and the marker is the style's own (`-a` under `.asterisk` fails at the
    // marker).
    in_av4(FAULT_MARKER_NO_LOOKAHEAD, |c, a| {
        let marker = [
            (".dash", "-"),
            (".asterisk", "*"),
            (".plus", "+"),
            (".numDot", "1."),
            (".parenAfter", "1)"),
        ]
        .iter()
        .find(|(style, _)| c.expr.contains(style))
        .map(|(_, m)| *m);
        let Some(marker) = marker else {
            return false;
        };
        let rest = c.input.strip_prefix(marker).unwrap_or("");
        names_any(c, &["listItemFn.marker"])
            && plain_ctx(c)
            && lean_status(a, &c.id) == "error"
            && c.input.starts_with(marker)
            && !rest.is_empty()
            && !rest.starts_with(' ')
            && !rest.starts_with('\n')
            && !rest.starts_with("\r\n")
    });
}

/// `descItemFn` without `recoverSkip` around its body (`DI-body-recover-skip`).
#[test]
fn desc_body_no_recover() {
    // Narrowed after the first run: not where a code block inside the body recovers its own
    // error, and not with a saved position (the colon fails first).
    in_av4(FAULT_DESC_BODY_NO_RECOVER, |c, _| {
        labelled(c, "DI-body-recover-skip", "descItemFn")
            && plain_ctx(c)
            && !c.input.contains("```")
    });
}

/// `descItemFn.colon` without the space lookahead (`DI-colon-lookahead-fail`, direct calls).
#[test]
fn colon_no_space() {
    // Rewritten after the first run (no witness: the label is on the list functions): the
    // direct colon cases whose colon is followed by a character other than a space.
    in_av4(FAULT_COLON_NO_SPACE, |c, a| {
        names_any(c, &["descItemFn.colon"])
            && plain_ctx(c)
            && lean_status(a, &c.id) == "error"
            && [":a", ":\ta", ":\ra", ":\na", "::: a"].contains(&c.input.as_str())
    });
}

/// `blockquoteFn` without its final `wsFallback` (`BQ-trailing-fallback`, direct calls).
#[test]
fn quote_no_fallback() {
    // Narrowed after the first run: with contents, their last token records the end of the
    // line itself; the witnesses are the empty block quotes.
    in_av4(FAULT_QUOTE_NO_FALLBACK, |c, _| {
        labelled(c, "BQ-trailing-fallback", "blockquoteFn") && covers_any(c, &["BQ-contents-empty"])
    });
}

/// `unorderedListFn` without `withPositionHere`: a misaligned item joins the list
/// (`UL-misaligned`).
#[test]
fn ul_no_position() {
    // Narrowed after the first run: not with `end=` (`av4-ul-end-mis` ends before the
    // misaligned item) or a saved position at the list's column.
    in_av4(FAULT_UL_NO_POSITION, |c, _| {
        labelled(c, "UL-misaligned", "unorderedListFn") && plain_ctx(c)
    });
}

/// `orderedListFn` without `withPositionHere` (`OL-misaligned`).
#[test]
fn ol_no_position() {
    in_av4(FAULT_OL_NO_POSITION, |c, _| {
        labelled(c, "OL-misaligned", "orderedListFn") && plain_ctx(c)
    });
}

/// `definitionListFn`'s lookahead without the space (`DL-atomic-fail` on a colon followed by
/// another character, direct calls Lean answers with an error).
#[test]
fn dl_no_space() {
    in_av4(FAULT_DL_NO_SPACE, |c, a| {
        labelled(c, "DL-atomic-fail", "definitionListFn")
            && lean_status(a, &c.id) == "error"
            && c.input.starts_with(':')
            && !c.input.starts_with(": ")
    });
}

/// `codeFrom` ending a code line at three backticks for a wider fence
/// (`CB-line-fence-shorter` with a fence of four or more).
#[test]
fn code_from_width_three() {
    // Narrowed after the first run: a direct `codeFrom` of width 3 is the same parser; the
    // witnesses are blocks opened by four backticks and direct calls of width 4 on a line of
    // exactly three.
    in_av4(FAULT_CODE_FROM_WIDTH_THREE, |c, _| {
        (labelled(c, "CB-line-fence-shorter", "codeBlockFn")
            && !names_any(c, &["codeFrom"])
            && c.input.starts_with("````"))
            || (names_any(c, &["codeFrom"])
                && last_nat(c) == Some(4)
                && c.input.trim_start_matches(' ').starts_with("```")
                && !c.input.trim_start_matches(' ').starts_with("````"))
    });
}

/// `closeFence` accepting an extra backtick (`CB-close-extra-backtick`).
#[test]
fn close_fence_extra_ok() {
    in_av4(FAULT_CLOSE_FENCE_EXTRA_OK, |c, _| {
        labelled(c, "CB-close-extra-backtick", "codeBlockFn")
    });
}

/// `blankCodeLine` without the indentation of the next line (`CB-line-blank` through
/// `blankCodeLine` with a column above 0 and an indented next line).
#[test]
fn blank_no_eat_indent() {
    in_av4(FAULT_BLANK_NO_EAT_INDENT, |c, _| {
        names_any(c, &["blankCodeLine"])
            && !c.id.starts_with("av4-blank-0-")
            && c.input.contains("\n ")
    });
}

/// `codeBlockFn` without `recoverUnindent` (`CB-recover-unindent`).
#[test]
fn code_no_unindent() {
    // Narrowed after the first run: the label is on every code block; the witnesses are
    // those where Lean recorded an error of the closer or the end of the input.
    // Second run (no witness: the label is on 14 cases without an error): every direct code
    // block where Lean recorded such an error.
    in_av4(FAULT_CODE_NO_UNINDENT, |c, a| {
        let rec = lean_recovered(a, &c.id);
        c.expr.starts_with("Lean.Doc.Parser.codeBlockFn")
            && (rec.contains("closing '`")
                || rec.contains("extra `")
                || rec.contains("unterminated code block"))
    });
}

/// `guardOpenerSize` accepting a delimiter as long as `maxDirective` (`DV-guard-equal`).
#[test]
fn guard_le() {
    // Narrowed after the first run: where the outer directive opens (a `maxDirective` below
    // three fails it first).
    // Second run (no witness): the direct calls of `guardOpenerSize` with a delimiter as long
    // as `maxDirective` (Lean: `Too many ':'s here`).
    in_av4(FAULT_GUARD_LE, |c, _| {
        covers_any(c, &["DV-guard-equal"]) && names_any(c, &["guardOpenerSize"])
    });
}

/// `closeDelimiter` without its `checkIndentEq` (`DV-close-indent-fails`: a closer at another
/// column; written after the first run, which showed the first fault, a closer followed by
/// another colon accepted, invisible: `bolThen` reports every failure of the closer as its
/// description where the closer stopped, and `lineEnd` fails there too).
#[test]
fn close_delim_no_indent() {
    // Second run: through `directiveFn` only (a direct `closeDelimiter` with a saved position
    // fails at the closer's text first, without one `checkIndentEq` checks nothing).
    in_av4(FAULT_CLOSE_DELIM_NO_INDENT, |c, _| {
        // Third run: not the `*-c0-at-start-*` cases, whose content line below the opener's
        // column ends the contents; the closer is then read at that line's text, where
        // `strFn` fails with the same description at the same position.
        labelled(c, "DV-close-indent-fails", "directiveFn")
            && !names_any(c, &["closeDelimiter"])
            && !c.id.contains("-at-start-")
    });
}

/// `directiveFn` without the lower `maxDirective` for its contents
/// (`DV-contents-nested-too-many`).
#[test]
fn directive_max_not_set() {
    // Narrowed after the first run: where the outer directive opens.
    in_av4(FAULT_DIRECTIVE_MAX_NOT_SET, |c, a| {
        // Second run: and no `maxDirective` of the context (`av4-dv-d4-nested-larger`: the
        // outer `maxDirective` 4 stops the inner `::::` as the lowered one does).
        labelled(c, "DV-contents-nested-too-many", "directiveFn")
            && lean_status(a, &c.id) == "ok"
            && !c.expr.contains("maxDirective")
    });
}

/// `withDelimiter`'s `missing` arm running `p` (`DV-withdelimiter-missing`).
#[test]
fn delimiter_missing_runs() {
    in_av4(FAULT_DELIMITER_MISSING_RUNS, |c, _| {
        covers_any(c, &["DV-withdelimiter-missing"])
    });
}

/// The author's case of 330 nested unordered lists through `blocksFn` (Lean: `ok`):
/// `blocksFn` → `blockFn` → `unorderedListFn` → `listItemFn` → `blocksFn`.
const DEEP_LISTS: &str = "av4-deep-ul-330-blocks";

/// The outcome of the case `id` of AV4, replayed on a thread with `stack` bytes.
fn deep_outcome(id: &'static str, stack: usize, guard_removed: bool) -> Outcome {
    let handle = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let (cases, answers) = fixtures_of(AV4);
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

/// Gate G-DEPTH (unit) for the block nesting of step V4 (decision N3.5): on a 2 MiB thread the
/// 330-level list nesting stops at the named depth limit of the native guard.
#[test]
fn deep_lists_stop_at_the_guard() {
    let outcome = deep_outcome(DEEP_LISTS, 2 << 20, false);
    assert!(
        matches!(&outcome, Outcome::Gap(name, None) if name == "depth limit"),
        "{outcome:?}"
    );
}

/// The planted fault of G-DEPTH (unit): with the guard removed, on a 1 GiB thread (never on a
/// small stack), the same case runs through and gives real Lean's answer.
#[test]
fn deep_lists_without_the_guard() {
    let outcome = deep_outcome(DEEP_LISTS, 1 << 30, true);
    assert_eq!(outcome, Outcome::Identical);
}

/// The stack one native level of the block nesting costs (decision N3.5, gate G-DEPTH "stack per
/// level"; stop condition of V4: more than half the 2 MiB stack at 160 levels). Each shape nests
/// 120 levels through `blocksFn` on a 256 MiB thread with the depth marks of the guard
/// ([`ParserState::depth_marks`]); the lowest address per depth, first to last depth, divided
/// by the levels between them. Printed in both profiles; checked against half of 2 MiB at
/// [`DEFAULT_MAX_DEPTH`] levels in a release build (the build of the corpus pass, whose thread
/// has 1 GiB besides; the debug figure is reported, as the engine's own measurement reports
/// both). Measured 2026-12-08 (release): ul 6,101, ol 5,736, quote 3,213, dl 6,005, directive
/// 4,403 bytes per level; 160 levels of the worst use 976,160 bytes of 1,048,576.
#[test]
fn stack_bytes_per_block_level() {
    use oxilean_syntax::engine::core_env::core_engine;
    use oxilean_syntax::native::verso::contexts::BlockCtxt;
    use oxilean_syntax::native::verso::document::blocks_fn;
    use oxilean_syntax::parser::{
        run_parser_fn, InputContext, ParserModuleContext, ParserState, DEFAULT_MAX_DEPTH,
    };
    use oxilean_syntax::syntax::BytePos;
    use std::collections::BTreeMap;
    use std::sync::Arc;
    let n = 120usize;
    let shapes: Vec<(&str, String)> = vec![
        ("ul", format!("{}a\n", "- ".repeat(n))),
        ("ol", format!("{}a\n", "1. ".repeat(n))),
        ("quote", format!("{}a\n", "> ".repeat(n))),
        ("dl", {
            let mut s = String::new();
            for i in 0..n {
                s.push_str(&" ".repeat(2 * i));
                s.push_str(": t\n\n");
            }
            s.push_str(&" ".repeat(2 * n));
            s.push_str("a\n");
            s
        }),
        ("directive", {
            let mut s = String::new();
            for i in 0..n {
                s.push_str(&":".repeat(3 + n - i));
                s.push_str("d\n");
            }
            s.push_str("a\n");
            for i in (0..n).rev() {
                s.push_str(&":".repeat(3 + n - i));
                s.push('\n');
            }
            s
        }),
    ];
    let results = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let engine = core_engine().unwrap_or_else(|e| panic!("{e:?}"));
            shapes
                .into_iter()
                .map(|(name, input)| {
                    let mut s = ParserState::new(&input, BytePos::new(0));
                    s.max_depth = 100_000;
                    s.depth_marks = Some(Vec::new());
                    run_parser_fn(
                        &blocks_fn(&BlockCtxt::default()),
                        InputContext::new(&input, "<input>"),
                        ParserModuleContext::new(Arc::new(engine.env.clone())),
                        engine.env.state.token_table(),
                        &mut s,
                    );
                    let mut lowest: BTreeMap<usize, usize> = BTreeMap::new();
                    for &(depth, addr) in s.depth_marks.as_deref().unwrap_or(&[]) {
                        let e = lowest.entry(depth).or_insert(addr);
                        *e = (*e).min(addr);
                    }
                    let first = lowest.iter().next().map(|(d, a)| (*d, *a));
                    let last = lowest.iter().next_back().map(|(d, a)| (*d, *a));
                    let bytes = match (first, last) {
                        (Some((d0, a0)), Some((d1, a1))) if d1 > d0 => a0.abs_diff(a1) / (d1 - d0),
                        _ => 0,
                    };
                    let depth = last.map(|(d, _)| d).unwrap_or(0);
                    (name, bytes, depth, s.has_error())
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|e| panic!("spawn: {e}"))
        .join()
        .unwrap_or_else(|_| panic!("the measuring thread panicked"));
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let mut worst = 0;
    for (name, bytes, depth, error) in &results {
        eprintln!(
            "verso depth ({profile}): {name}: {bytes} bytes per level, {depth} levels, error {error}"
        );
        assert!(*depth >= 100, "{name}: only {depth} levels");
        worst = worst.max(*bytes);
    }
    eprintln!(
        "verso depth ({profile}): worst {worst} bytes per level; {DEFAULT_MAX_DEPTH} levels use {}",
        worst * DEFAULT_MAX_DEPTH
    );
    if !cfg!(debug_assertions) {
        assert!(worst * DEFAULT_MAX_DEPTH <= (2 << 20) / 2);
    }
}
