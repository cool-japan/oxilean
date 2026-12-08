//! **The engine's planted faults** (phase 3a, gates G-c and G-d; feature `instrument-faults`).
//!
//! Each fault is switched on ([`oxilean_syntax::engine::faults::with_fault`]) while every
//! oracle case of `tests/engine/cases.rs` runs; the cases whose line then differs from real
//! Lean's (`tests/fixtures/engine/engine_prims.out`) must be exactly the ones listed here, which
//! were written before the first run (`Gate::assert_caught`, one check per case). Without a
//! fault every case gives Lean's line (`tests/engine_oracle.rs`), so a listed case that does not
//! break is a fault the oracles do not see, and an unlisted one is a fault that reaches further
//! than its reasoning says.
//!
//! The cache-off pass (`NoTokenCache`, G-c) is the same comparison with the token cache
//! disabled: only the cases where Lean's answer depends on the cache bypassing the forbidden
//! token check may change.
//!
//! The tables go to `OXILEAN_SYNTAX_OUT` (or the temporary directory): per fault the failed
//! checks (`<fault>.caught.txt`) and the differing lines, decoded (`<fault>.lines.txt`).
//!
//! **Lists amended after the first run** (the lists as first written are in the comments;
//! phase 3d's new cases joined two older lists, `fault_index_wrong_ident_behavior` and
//! `fault_category_antiquot_after_parsers`, see there; the three lists of 3d were caught as
//! written):
//! `OrelseKeepsError` breaks more than predicted, because the right side then runs on a failed
//! state, so it fails or misreads its result even where it would fail anyway (the merge cases)
//! and wherever an antiquotation parser tries alternatives (`ident` on `$x`); `NodeNoWrapOnFailure`
//! breaks less (`leadingNode` checks the precedence outside its node).

#[path = "engine/mod.rs"]
mod engine;
mod grammar;
#[allow(dead_code)]
#[path = "gold/table.rs"]
mod table;

use engine::cases::{cases_3a, cases_3b, Case};
use engine::oracle::{decode_line, lean_lines, run_case, state_line, ORACLE_OUT};
use engine::quot;
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::parser::ParserState;
use std::collections::BTreeMap;
use std::path::PathBuf;
use table::Gate;

fn out_dir() -> PathBuf {
    let dir = match std::env::var_os("OXILEAN_SYNTAX_OUT") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => std::env::temp_dir().join("oxilean-syntax-engine"),
    };
    let dir = dir.join("w9-3a-faults");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir
}

/// The toolchain records whose information changes under `InfoOwnOptional`: measured on the
/// first run (not predicted; the fault is a planted disagreement, and the test's point is that
/// every one of them is reported as one).
const INFO_OWN_OPTIONAL_RECORDS: usize = 86;

/// The cases that reach a primitive the engine does not implement (as in
/// `tests/engine_oracle.rs`).
const GAP_CASES: &[&str] = &["doc-verso"];

/// The text of the check of one case.
fn check(id: &str) -> String {
    format!("case {id} gives Lean's line")
}

/// Runs every case of phase 3a with `fault` on; the gate expects each case to give Lean's line.
fn caught(name: &str, fault: EngineFault, breaks: &[&str]) {
    caught_in(cases_3a(), name, fault, breaks);
}

/// Runs every case of `cases` with `fault` on; the gate expects each case to give Lean's line.
fn caught_in(cases: &[Case], name: &str, fault: EngineFault, breaks: &[&str]) {
    caught_runs(&[(cases, run_case, lean_lines())], name, fault, breaks);
}

/// The runner of one list of cases.
type Runner = fn(&Case) -> Result<ParserState, String>;

/// Phase 3c: runs every oracle case of the engine with `fault` on (the cases of phases 3a and
/// 3b against `engine_prims.out`, the quotation cases of `tests/engine/quot.rs` against
/// `quotations.out` in the environment of their program).
fn caught_3c(name: &str, fault: EngineFault, breaks: &[&str]) {
    let all: Vec<Case> = cases_3a().iter().chain(cases_3b()).copied().collect();
    caught_runs(
        &[
            (&all, run_case, lean_lines()),
            (quot::CASES, quot::run_case, quot::lean_lines()),
        ],
        name,
        fault,
        breaks,
    );
}

/// Runs every case of every list with `fault` on; the gate expects each case to give the line
/// of its list's Lean output.
fn caught_runs(
    runs: &[(&[Case], Runner, BTreeMap<String, String>)],
    name: &str,
    fault: EngineFault,
    breaks: &[&str],
) {
    caught_runs_checked(runs, None, name, fault, breaks);
}

/// The check of what Lean prints on standard error (phase 3d).
const STDERR: &str = "the standard error of the cases of engine_prims.out is Lean's";

/// Phase 3d (gate G-q): [`caught_3c`] and one check more, [`STDERR`]: what the engine records
/// of Lean's standard error over the cases of `engine_prims.out` (the panics of
/// `SyntaxStack.back`, the traces of `dbgTraceState` with the syntax Lean's formatter prints)
/// is the stored output's, line by line, as `tests/engine_oracle.rs` requires without a fault.
fn caught_3d(name: &str, fault: EngineFault, breaks: &[&str]) {
    let all: Vec<Case> = cases_3a().iter().chain(cases_3b()).copied().collect();
    caught_runs_checked(
        &[
            (&all, run_case, lean_lines()),
            (quot::CASES, quot::run_case, quot::lean_lines()),
        ],
        Some(&all),
        name,
        fault,
        breaks,
    );
}

/// [`caught_runs`], and with `stderr_of` the check [`STDERR`] over those cases.
fn caught_runs_checked(
    runs: &[(&[Case], Runner, BTreeMap<String, String>)],
    stderr_of: Option<&[Case]>,
    name: &str,
    fault: EngineFault,
    breaks: &[&str],
) {
    let mut gate = Gate::start(&out_dir(), name);
    let mut lines = Vec::new();
    with_fault(fault, || {
        for (case, run, lean) in runs
            .iter()
            .flat_map(|(cases, run, lean)| cases.iter().map(move |c| (c, run, lean)))
        {
            let Some(line) = lean.get(case.id) else {
                continue;
            };
            let same = match run(case) {
                Ok(s) if s.gap.is_none() => {
                    let ours = state_line(case.id, &s);
                    if ours != *line {
                        lines.push(format!(
                            "{}\n  with the fault: {}\n  lean:           {}",
                            case.id,
                            decode_line(&ours),
                            decode_line(line)
                        ));
                    }
                    ours == *line
                }
                // A gap case stays the same gap.
                Ok(_) => {
                    let unchanged = GAP_CASES.contains(&case.id);
                    if !unchanged {
                        lines.push(format!("{}: a gap with the fault", case.id));
                    }
                    unchanged
                }
                Err(e) => {
                    lines.push(format!("{}: {e}", case.id));
                    false
                }
            };
            gate.expect(&check(case.id), 1, u64::from(same));
        }
        if let Some(cases) = stderr_of {
            let ours: Vec<String> = cases
                .iter()
                .filter(|c| !GAP_CASES.contains(&c.id))
                .filter_map(|c| run_case(c).ok())
                .flat_map(|s| s.lean_stderr)
                .flat_map(|e| e.lines().map(str::to_owned).collect::<Vec<_>>())
                .collect();
            let lean: Vec<&str> = ORACLE_OUT
                .lines()
                .filter(|l| !l.starts_with("R\t"))
                .collect();
            let same = ours.iter().map(String::as_str).eq(lean.iter().copied());
            if !same {
                lines.push(format!(
                    "{STDERR}: no\n  with the fault:\n{}",
                    ours.join("\n")
                ));
            }
            gate.expect(STDERR, 1, u64::from(same));
        }
    });
    let path = out_dir().join(format!("{name}.lines.txt"));
    std::fs::write(&path, lines.join("\n")).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    // A listed break is a case id, or the check [`STDERR`] itself.
    let want: Vec<String> = breaks
        .iter()
        .map(|id| {
            if *id == STDERR {
                STDERR.to_owned()
            } else {
                check(id)
            }
        })
        .collect();
    let want: Vec<&str> = want.iter().map(String::as_str).collect();
    gate.assert_caught(&want);
}

#[test]
fn fault_orelse_keeps_error() {
    caught(
        "fault-orelse-keeps-error",
        EngineFault::OrelseKeepsError,
        // Written before the first run: or-second, or-consumed-ok, or-second-late, or-identeq,
        // atomic-or, sepby-antiquot-splice. Amended after it (see the module documentation):
        // every `orelse` whose left side fails without consuming breaks, also when the right
        // side fails too (the merge cases) and inside the antiquotation parsers of `ident`.
        &[
            "or-second",
            "or-merge",
            "or-merge3",
            "or-merge-eq",
            "or-consumed-ok",
            "or-second-late",
            "or-identeq",
            "or-identeq-none",
            "or-antiquot-merge",
            "or-antiquot-longest",
            "atomic-or",
            "ident-antiquot",
            "ident-dollar-only",
            "sepby-antiquot-splice",
            "accept-lhs-antiquot",
            // GK-8 (w9c-fixes): the case `hyg-discarded`, added after this list, is an `orelse`
            // whose left side fails without consuming; it breaks like the others (measured at
            // its first run with the fault, logged).
            "hyg-discarded",
            // "gap-antiquot-nested" was listed in 3a (a gap that the fault changed); it is a case
            // of phase 3b since the category parser exists and is run by the 3b faults.
        ],
    );
}

#[test]
fn fault_many_accepts_no_progress() {
    caught(
        "fault-many-accepts-no-progress",
        EngineFault::ManyAcceptsNoProgress,
        &["many-skip", "many-pushnone", "many-opt", "many1-skip"],
    );
}

#[test]
fn fault_sep_by_trailing_inverted() {
    caught(
        "fault-sep-by-trailing-inverted",
        EngineFault::SepByTrailingInverted,
        &[
            "sepby-trail-no",
            "sepby-trail-yes",
            "sepby-trail-yes-more",
            "sepby1-trail-no",
            "sepby1-trail-yes",
        ],
    );
}

#[test]
fn fault_col_gt_counts_bytes() {
    caught(
        "fault-col-gt-counts-bytes",
        EngineFault::ColGtCountsBytes,
        &["colgt-unicode"],
    );
}

#[test]
fn fault_node_no_wrap_on_failure() {
    caught(
        "fault-node-no-wrap-on-failure",
        EngineFault::NodeNoWrapOnFailure,
        &[
            "node-fail-late",
            "node-fail-first",
            "node-error-msg",
            "node-pending",
            "lnode-bad",
            // `lnode-prec` was listed before the first run and removed after it: `leadingNode`
            // runs `checkPrec` before (outside) its `node`, so the node never sees that failure.
            "declid-skip-end",
        ],
    );
}

/// G-c: the token cache off. Only the case where Lean accepts a forbidden token because a
/// lookahead cached it changes (`bypass-atom`: real Lean's line is `ok` with the atom `"do"`);
/// `bypass-ident` is Lean's `error` either way (identifiers are checked outside the cache) and
/// `bypass-other-pos` reads the forbidden token at a position the cache does not hold.
#[test]
fn cache_off_changes_only_the_forbidden_bypass() {
    caught("cache-off", EngineFault::NoTokenCache, &["bypass-atom"]);
}

/// Phase 3b (G-i on the fixtures): a tie of the longest match keeps the first candidate instead
/// of making a choice node. Written before the first run.
#[test]
fn fault_longest_match_first_on_tie() {
    caught_in(
        cases_3b(),
        "fault-longest-match-first-on-tie",
        EngineFault::LongestMatchFirstOnTie,
        &["choice-tie"],
    );
}

/// Phase 3b: a trailing parser runs with `lhsPrec = maxPrec` instead of the precedence of the
/// left side, so a non-associative operator chains. Written before the first run: cat-lhsprec.
/// Amended after it: cat-trailing-stop too (the failed trailing attempt at `)` leaves the
/// `lhsPrec` the fault set, so the final `lhsPrec` differs although the tree is the same).
#[test]
fn fault_trailing_ignores_lhs_prec() {
    caught_in(
        cases_3b(),
        "fault-trailing-ignores-lhs-prec",
        EngineFault::TrailingIgnoresLhsPrec,
        &["cat-lhsprec", "cat-trailing-stop"],
    );
}

/// Phase 3b: the index of a category treats identifiers with the wrong behaviour (`default`
/// as `symbol`, `symbol` and `both` as `default`). Written before the first run: every case
/// reading an identifier in the term or level category too (22 cases). Amended after the first
/// run (4 cases): Lean's `symbol` behaviour falls back to the parsers indexed by `ident` when
/// no parser is indexed by the identifier's text, so `default` read as `symbol` changes nothing
/// for identifiers that are no first token; only the categories with `symbol` or `both`
/// behaviour (tactic, attribute, priority) lose the parsers indexed by a non-keyword.
///
/// Phase 3d added cases that reach those categories through `parserOfStack`; the first run with
/// them (2026-12-04, `w9-3d.PROGRESS.md`) caught two more, both of the rule above:
/// `pos-cat-tactic` (`simp` in the tactic category) and `pos-dynquot-prio` (`default` in the
/// priority category). They were added after that run.
#[test]
fn fault_index_wrong_ident_behavior() {
    caught_in(
        cases_3b(),
        "fault-index-wrong-ident-behavior",
        EngineFault::IndexWrongIdentBehavior,
        &[
            "cat-tactic-both",
            "cat-tactic-seq",
            "cat-attr-symbol",
            "cat-prio",
            "pos-cat-tactic",
            "pos-dynquot-prio",
        ],
    );
}

/// G-b's planted disagreement: the engine algebra computes the information of
/// `optionalNoAntiquot` itself (its argument's, without `toOptional`). The engine variant of the
/// toolchain gate must then report records where the two algebras disagree, and only such
/// records (every difference is a disagreement, none a difference from the stored values that
/// the information algebra shares).
#[test]
fn fault_info_own_optional() {
    use grammar::harness::{compute_engine, measure, strip, Group};
    use oxilean_syntax::grammar::{embedded, LayerKind};
    let side = [
        embedded::CORE_ALIASES,
        embedded::CORE_MAPPINGS,
        embedded::CORE_CONSTS,
    ]
    .concat();
    let report = with_fault(EngineFault::InfoOwnOptional, || {
        measure(
            &Group {
                name: "core",
                lower: &[],
                kind: LayerKind::Core,
                text: embedded::CORE_JSONL,
                extra: &side,
            },
            &strip,
            &compute_engine,
        )
    });
    let path = out_dir().join("fault-info-own-optional.lines.txt");
    std::fs::write(&path, report.diffs.join("\n"))
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let not_disagreements: Vec<&String> = report
        .diffs
        .iter()
        .filter(|d| !d.contains("the engine algebra and the information algebra disagree"))
        .collect();
    eprintln!(
        "fault-info-own-optional: {} records, {} different",
        report.records, report.different
    );
    assert!(report.different > 0, "the planted disagreement is not seen");
    assert!(not_disagreements.is_empty(), "{not_disagreements:?}");
    assert_eq!(report.different, INFO_OWN_OPTIONAL_RECORDS);
}

/// The case ids of a list written as text (one or more per line, separated by white space).
fn ids(list: &str) -> Vec<&str> {
    list.split_whitespace().collect()
}

/// G-o (phase 3c): the category antiquotation tried **after** the category's parsers (`p <|>
/// antiquot` instead of `withAntiquotFn antiquot p acceptLhs`): exactly the 62 cases of
/// [`AFTER_PARSERS`] (61 since phase 3c, `pos-dynquot-term` since 3d).
///
/// The list written before the first run (rule: every case whose Lean stack holds a node
/// `<x>.pseudo.antiquot`) had 61 cases too, but not the same 61; the first run (2026-12-02,
/// `w9-3c.PROGRESS.md`) caught 7 cases it did not list and missed 7 it listed, and the list was
/// replaced by the measured one, each deviation read from the decoded lines:
/// * Not changed (7): `q-term-fun-binder`, `q-term-fun-binders`, `q-cmd-def-binders`,
///   `q-cmd-open-in` hold `funBinder.pseudo.antiquot`, `bracketedBinder.pseudo.antiquot` and
///   `openDecl.pseudo.antiquot`, pseudo-kinds of other parsers' `mkAntiquot`, not of a
///   category (the rule matched any `pseudo.antiquot`); `q-term-named`, `q-term-nested-named`,
///   `q-cmd-anti-named` are antiquotations named by the category (`$x:term`), which no other
///   parser's antiquotation accepts: `mkAntiquot` is `atomic`, so every leading parser fails at
///   the start, `<|>` reaches the category antiquotation with the same state, and the result is
///   Lean's.
/// * Changed although not listed (7): the failing inputs `q-term-alone` (`$`),
///   `q-term-space`, `q-term-escaped-space`, `q-term-colon-end`, `q-term-named-other`,
///   `q-term-splice-alone`, `q-term-trailing-fail`: Lean ends with the category parsers' failure
///   (`(Lean.Parser.Term.doForward <missing>)`), the reversed order with the antiquotation's
///   partial node (`(term.pseudo.antiquot "$" … <missing>)`), same position and message.
///
/// Phase 3d: the case `pos-dynquot-term` (`` `(term| f $x 1) ``, the antiquotation `$x` in the
/// category `term` of a dynamic quotation, parsed since `parserOfStack` exists) was added after
/// the first run with the 3d cases caught it (2026-12-04), the 62nd; the rule is the 61's.
#[test]
fn fault_category_antiquot_after_parsers() {
    caught_3c(
        "fault-category-antiquot-after-parsers",
        EngineFault::CategoryAntiquotAfterParsers,
        &ids(AFTER_PARSERS),
    );
}

/// The cases [`fault_category_antiquot_after_parsers`] must change (measured, see there).
const AFTER_PARSERS: &str = "
cat-antiquot q-cache-category-twice q-cmd-anti q-cmd-check q-cmd-def q-cmd-two q-depth0-anti
q-eiq-quot q-eiq-term q-quot-command q-quot-commands q-quot-escaped q-quot-nested
q-quot-tactic-seq q-quot-term q-quot-unclosed q-quot-w9 q-quot-w9-anti q-quot-w9-nested
q-tac-anti q-tac-exact q-tac-paren q-tac-seq q-term-alone q-term-anti q-term-anti-plus
q-term-app-arg q-term-app-two q-term-colon-end q-term-colon-space q-term-escaped
q-term-escaped-space q-term-escaped-twice q-term-field q-term-hole q-term-list-elems
q-term-list-mixed q-term-list-splice q-term-list-suffix q-term-many-suffix q-term-named-other
q-term-nested q-term-nested-anti q-term-opt-type q-term-paren q-term-proj q-term-space
q-term-splice-alone q-term-trailing-fail q-w9-anti q-w9-list q-w9-list-elems q-w9-list-splice
q-w9-many q-w9-named q-w9-opt q-w9-opt-splice q-w9-term q-w9-trailing-both q-w9-trailing-lhs
q-w9-trailing-rhs
pos-dynquot-term
";

/// G-o (phase 3c): a suffix splice that does not wrap (`withAntiquotSuffixSplice` leaves the
/// antiquotation and its suffix on the stack instead of the node `<kind>.antiquot_suffix_splice`):
/// exactly the 16 cases of [`NO_WRAP`]. Written before the first run (rule: every case whose
/// Lean stack holds such a node); the first run caught exactly these.
#[test]
fn fault_suffix_splice_no_wrap() {
    caught_3c(
        "fault-suffix-splice-no-wrap",
        EngineFault::SuffixSpliceNoWrap,
        &ids(NO_WRAP),
    );
}

/// The cases [`fault_suffix_splice_no_wrap`] must change.
const NO_WRAP: &str = "
q-cmd-attr q-cmd-def-binders q-many-suffix q-quot-tactic q-quot-w9 q-sepby-elem q-sepby1-suffix
q-splice-suffix q-tac-simp q-term-fun-binders q-term-list-mixed q-term-list-suffix
q-term-many-suffix q-w9-list q-w9-many sepby-antiquot-splice
";

/// G-o (phase 3c), the brief's "`$` at depth 0 accepted" turned round: Lean accepts an
/// antiquotation at every quotation depth (rule E31; `mkAntiquot` and `withAntiquotFn` read no
/// depth), so the planted fault is the opposite reading, an antiquotation refused at depth 0:
/// exactly the 83 cases of [`REFUSED_AT_DEPTH_ZERO`].
///
/// The list written before the first run (rule: every case of depth 0 whose Lean stack holds an
/// antiquotation made by `withAntiquotFn` outside every quotation or inside `$( )`, and every
/// failing case of depth 0 with a `$` in its input) had 85 cases; the first run (2026-12-02,
/// `w9-3c.PROGRESS.md`) caught 83, 3 of them not listed, and the list was replaced by the
/// measured one, each deviation read from the decoded lines:
/// * Changed although not listed (3): `q-quot-w9`, `q-quot-w9-anti`, `q-quot-w9-nested`: the
///   quotation parser `declare_syntax_cat` generates has no `incQuotDepth`
///   (`declareSyntaxCatQuotParser`, `Lean/Elab/Syntax.lean:294-306`; the dumped record
///   `w9cat.quot` has none), so the antiquotations inside `` `(w9cat| …) `` are at depth 0 in
///   Lean too; the rule took every quotation for depth 1.
/// * Not changed (5): `q-quot-unclosed` (its `$` is inside a term quotation, depth 1);
///   `q-w9-alone`, `q-w9-colon-end`, `q-w9-named-term`, `q-w9-many-splice`: Lean's result is
///   the failure of `w9cat`'s own parser `"$" num` one byte further (the antiquotation, `atomic`,
///   failed at the `$` and its error is not merged with a later one), which is all that is left
///   when the antiquotation is refused.
#[test]
fn fault_antiquot_refused_at_depth_zero() {
    caught_3c(
        "fault-antiquot-refused-at-depth-zero",
        EngineFault::AntiquotRefusedAtDepthZero,
        &ids(REFUSED_AT_DEPTH_ZERO),
    );
}

/// The cases [`fault_antiquot_refused_at_depth_zero`] must change (measured, see there).
const REFUSED_AT_DEPTH_ZERO: &str = "
accept-lhs-antiquot cat-antiquot gap-antiquot-nested ident-antiquot ident-antiquot-kind
ident-dollar-only or-antiquot-longest or-antiquot-merge q-cache-category-twice q-cmd-anti
q-cmd-anti-named q-cmd-attr q-cmd-check q-cmd-def q-cmd-def-binders q-cmd-open-in q-cmd-two
q-depth0-anti q-many-suffix q-node-anti q-node-anti-anonymous q-node-anti-named q-opt-splice
q-opt-suffix q-quot-w9 q-quot-w9-anti q-quot-w9-nested q-sepby-elem q-sepby-elems
q-sepby1-suffix q-splice-suffix q-splice-suffix-splice q-tac-anti q-tac-exact q-tac-first
q-tac-paren q-tac-seq q-tac-simp q-tac-simp-at q-term-alone q-term-anti q-term-anti-plus
q-term-app-arg q-term-app-two q-term-colon-end q-term-colon-space q-term-escaped
q-term-escaped-space q-term-escaped-twice q-term-field q-term-fun-binder q-term-fun-binders
q-term-hole q-term-list-elems q-term-list-mixed q-term-list-splice q-term-list-suffix
q-term-many-suffix q-term-named q-term-named-ident q-term-named-other q-term-nested
q-term-nested-anti q-term-nested-named q-term-opt-type q-term-paren q-term-proj q-term-space
q-term-splice-alone q-term-trailing-fail q-w9-anti q-w9-list q-w9-list-elems q-w9-list-splice
q-w9-many q-w9-named q-w9-opt q-w9-opt-splice q-w9-term q-w9-trailing-both q-w9-trailing-lhs
q-w9-trailing-rhs sepby-antiquot-splice
";

/// G-n on the oracles: the key of the parser cache without the quotation depth. Only
/// `q-cache-key-depth` sees it (the same parser at the same position, first at depth 0, then at
/// depth 1 where `evalInsideQuot` evaluates `Term.hole`: with the depth outside the key the
/// second call hits the failure of the first). Written before the first run.
#[test]
fn fault_parser_cache_key_without_quot_depth() {
    caught_3c(
        "fault-parser-cache-key-without-quot-depth",
        EngineFault::ParserCacheKeyWithoutQuotDepth,
        &["q-cache-key-depth"],
    );
}

/// G-n on the oracles: the key of the parser cache without the forbidden tokens. Only
/// `q-cache-key-forbidden` sees it (`ident` on `a` fails under `withForbidden "a"`; with the
/// forbidden tokens outside the key the call without them hits that failure). Written before
/// the first run.
#[test]
fn fault_parser_cache_key_without_forbidden() {
    caught_3c(
        "fault-parser-cache-key-without-forbidden",
        EngineFault::ParserCacheKeyWithoutForbidden,
        &["q-cache-key-forbidden"],
    );
}

/// G-n on the oracles: the token cache checks the forbidden token on a hit (Lean's
/// `mkTokenAndFixPos` does not). Only `bypass-atom` sees it. Written before the first run.
#[test]
fn fault_token_cache_checks_forbidden() {
    caught_3c(
        "fault-token-cache-checks-forbidden",
        EngineFault::TokenCacheChecksForbidden,
        &["bypass-atom"],
    );
}

/// G-n on the oracles: the parser cache off. Only `q-cache-recovered` sees it (a hit pushes the
/// cached result without the recovered errors of the parse it caches; without the cache the
/// second parse reports its recovered error again). Written before the first run.
#[test]
fn parser_cache_off_changes_only_the_recovered_errors() {
    caught_3c(
        "parser-cache-off",
        EngineFault::NoParserCache,
        &["q-cache-recovered"],
    );
}

/// G-n on the oracles: both caches off: the cases of the two caches. Written before the first
/// run.
#[test]
fn caches_off_change_the_cases_of_both_caches() {
    caught_3c(
        "caches-off",
        EngineFault::NoCaches,
        &["bypass-atom", "q-cache-recovered"],
    );
}

/// GK-7 (the W9 gatekeeper): `withResetCacheFn` keeps a copy of the parser cache instead of
/// starting from an empty one. Only `q-cache-reset-token` sees it: `term` at 0 was cached under
/// the toolchain's token table (an application `w9tk x`) and is served again inside
/// `adaptUncacheableContextFn`, where `w9tk` is a token and Lean's fresh run fails.
/// `q-cache-reset-same-table` gets the same result from the cache as from a fresh run;
/// `q-cache-reset-token-alone` has nothing cached. Written before the first run.
#[test]
fn fault_parser_cache_kept_across_reset() {
    caught_3c(
        "parser-cache-kept-across-reset",
        EngineFault::ParserCacheKeptAcrossReset,
        &["q-cache-reset-token"],
    );
}

// --- phase 3d (gate G-q): the lists below were written before the first run ------------------

/// `parserOfStackFn` reads the name one element too deep: every case whose name is read at
/// `size - offset - 1` then meets the element below it (`missing` at the bottom of the stack, the
/// atom `` `( `` inside a dynamic quotation) and fails with "… is not an identifier". Not
/// broken: `pos-too-small` (refused before the read) and `pos-not-ident` (the same message for
/// the element below).
#[test]
fn fault_parser_of_stack_wrong_position() {
    caught_3d(
        "parser-of-stack-wrong-position",
        EngineFault::ParserOfStackWrongPosition,
        &[
            "pos-cat",
            "pos-cat-prec",
            "pos-cat-tactic",
            "pos-cat-error",
            "pos-const",
            "pos-const-descr",
            "pos-alias",
            "pos-alias-params",
            "pos-not-alias",
            "pos-unknown",
            "pos-unknown-escaped",
            "pos-ambiguous",
            "pos-open-const",
            "pos-not-one",
            "pos-offset",
            "pos-dynquot-term",
            "pos-dynquot-doelem",
            "pos-dynquot-prio",
            "pos-dynquot-unknown",
            "pos-dynquot-alias",
        ],
    );
}

/// `withFn f p` runs `p.fn` instead of `f p.fn` (and so `adaptCacheableContext` leaves the
/// context as it is): every case where the function changes the result. Not broken:
/// `withfn-reset` (an empty parser cache changes nothing for one identifier), `withfn-opendecl`
/// (`a` is no namespace, so `withOpenDeclFn` falls back to the parser as it is),
/// `withfn-setopt` and `withfn-setoptval` (the options set change nothing the parser reads),
/// `acc-prec-ok` (`checkPrec 50` passes under precedence 30 and under the default 0). Since
/// the W9 gatekeeper's fix GK-7 also `q-cache-reset-token` and `q-cache-reset-token-alone`:
/// the program's `withTokenAdded` is a `withFn` whose function adds the token (dropped, `w9tk`
/// stays an identifier and `term` succeeds); not `q-cache-reset-same-table` (the added token
/// `w9other` is not in the input). Amended after the first run of the new cases (logged in the
/// progress log of w9c-fixes with the measured set).
#[test]
fn fault_with_fn_drops_result() {
    caught_3d(
        "with-fn-drops-result",
        EngineFault::WithFnDropsResult,
        &[
            "withfn-atomic",
            "withfn-lookahead",
            "withfn-many",
            "withfn-many1",
            "withfn-many1-none",
            "withfn-manyaux",
            "withfn-optional",
            "withfn-open",
            "acc-prec",
            "acc-forbid",
            "acc-saved",
            "q-cache-reset-token",
            "q-cache-reset-token-alone",
        ],
    );
}

/// The pretty printer never breaks a line for the width: only the traces whose syntax is wider
/// than 120 columns change (`dbg-binder`, `dbg-wrap`), which are on standard error, not in any
/// `R` line (the messages of `parserOfStack` print short identifiers).
#[test]
fn fault_format_ignores_width() {
    caught_3d(
        "format-ignores-width",
        EngineFault::FormatIgnoresWidth,
        &[STDERR],
    );
}

// --- W10 step S0b (gate G-CACHE-UNIT): the nested-run helpers ---------------------------------

/// The unit case `nested-cache-collision` through the public API (the same case is a unit test of
/// `oxilean_syntax::native::nested`): the outer run caches a parser at position 0 of `"aaa"`; a
/// nested run on `"bb"` (`run_nested`) and a rerun from a fresh state (`run_fresh_state`) ask the
/// same key. Lean's fresh inner cache (`mkParserState`, `Lean/Parser/Extension.lean:547-548`)
/// gives the inner input's result and leaves the outer cache as it was; `Err` names what broke.
mod nested {
    use oxilean_syntax::name::Name;
    use oxilean_syntax::native::nested::{run_fresh_state, run_nested};
    use oxilean_syntax::parser::{
        with_cache_fn, CacheableParserContext, EmptyEnv, InputContext, ParserCacheEntry,
        ParserCacheKey, ParserContext, ParserFn, ParserModuleContext, ParserState,
    };
    use oxilean_syntax::syntax::{BytePos, SourceInfo, Syntax};
    use oxilean_syntax::token::TokenTable;
    use std::sync::Arc;

    fn context(input: &str) -> ParserContext {
        ParserContext::for_run(
            InputContext::new(input, "<outer>"),
            ParserModuleContext::new(Arc::new(EmptyEnv)),
            TokenTable::new(),
        )
    }

    /// ASCII letters as one atom, through the parser cache under `letters`.
    fn cached_letters() -> ParserFn {
        let letters: ParserFn = Arc::new(|c: &ParserContext, s: &mut ParserState| {
            let start = s.pos;
            let mut pos = start;
            while !c.input.at_end(pos) && c.input.get(pos).is_ascii_alphabetic() {
                pos = c.input.next(pos);
            }
            let text = c.input.extract(start, pos).to_owned();
            s.push_syntax(Syntax::atom(SourceInfo::None, &text));
            s.set_pos(pos);
        });
        with_cache_fn(Name::mk_simple("letters"), letters)
    }

    fn top(s: &ParserState) -> String {
        s.stx_stack
            .back()
            .map(|stx| stx.get_atom_val().to_owned())
            .unwrap_or_default()
    }

    pub fn nested_cache_collision() -> Result<(), String> {
        let mut broken = Vec::new();
        // run_nested: a new input.
        let c = context("aaa");
        let mut s = ParserState::new("aaa", BytePos::ZERO);
        cached_letters()(&c, &mut s);
        let inner = run_nested(
            &cached_letters(),
            InputContext::new("bb", "<superscript>"),
            &c,
            &mut s,
        );
        if top(&inner) != "bb" {
            broken.push(format!("run_nested read {:?}", top(&inner)));
        }
        if s.cache.parser_cache.len() != 1 {
            broken.push(format!(
                "run_nested: outer cache {}",
                s.cache.parser_cache.len()
            ));
        }
        // run_fresh_state: the same input, an outer entry the input does not give.
        let mut s = ParserState::new("aaa", BytePos::new(3));
        s.cache.parser_cache.insert(
            ParserCacheKey {
                context: CacheableParserContext::default(),
                parser_name: Name::mk_simple("letters"),
                pos: BytePos::ZERO,
            },
            ParserCacheEntry {
                stx: Syntax::atom(SourceInfo::None, "zzz"),
                lhs_prec: 0,
                new_pos: BytePos::new(3),
                error_msg: None,
            },
        );
        let inner = run_fresh_state(&cached_letters(), &c, BytePos::ZERO, &mut s);
        if top(&inner) != "aaa" {
            broken.push(format!("run_fresh_state read {:?}", top(&inner)));
        }
        if s.cache.parser_cache.len() != 1 {
            broken.push(format!(
                "run_fresh_state: outer cache {}",
                s.cache.parser_cache.len()
            ));
        }
        if broken.is_empty() {
            Ok(())
        } else {
            Err(broken.join("; "))
        }
    }
}

/// G-CACHE-UNIT: without a fault the case holds; with `EngineFault::Native { family: "nested",
/// fault: "shares-cache" }` it breaks for both helpers. Written before the first run: the inner
/// runs answer from the outer entries (`"aaa"` for the nested run, which hits the outer entry at
/// position 0; `"zzz"` for the rerun); a hit stores nothing, so the outer cache counts stay 1.
#[test]
fn fault_nested_shares_cache() {
    assert_eq!(nested::nested_cache_collision(), Ok(()));
    let fault = EngineFault::Native {
        family: oxilean_syntax::native::faults::NESTED,
        fault: oxilean_syntax::native::faults::SHARES_CACHE,
    };
    let broken = with_fault(fault, nested::nested_cache_collision);
    assert_eq!(
        broken,
        Err("run_nested read \"aaa\"; run_fresh_state read \"zzz\"".to_owned())
    );
}
