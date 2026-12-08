//! **The native oracle harness's own tests and its generator** (wave W10, step S0c1; decision
//! N5.2 of the native design). The harness is `tests/native/harness/` (case files, case
//! language, program generator, replay).
//!
//! * `native_program_writes` (ignored; `OXILEAN_NATIVE_CASES=<directory>`): writes `cases.lean`
//!   beside `cases.tsv` / `cases-port.tsv` of that directory. The family (imports of the
//!   program) is the directory's name when it is a family of the registry, otherwise its
//!   parent's (`handover/w10-oracles/<family>/<step>/`). Oracle authors run it from the release
//!   test binary, without cargo.
//! * `fixture_programs_are_current`: every step directory `tests/fixtures/native/<family>/<author
//!   step>/` has the `cases.lean` the generator writes (`program_is_current` per step directory;
//!   each family's replay test repeats it through `harness::steps::family_report`).
//! * `selftests/predicates.rs` (S0e): the predicates of Lean's `Char` against real Lean over
//!   every Unicode scalar value (`fixtures/char_predicates/`), a declared predicate and a helper
//!   that takes one against real Lean's lines of the self-check; `selftests/names.rs` (S0e):
//!   primes and guillemets in names, with the planted fault of the name reader.
//! * `selftests/steps.rs` (S0c1b): the step layout and the entry point `family_report`, the label
//!   check of `branches.tsv` and the antiquotation check of `antiquots.tsv`, each with its
//!   planted faults.
//! * The self-check (`tests/native/harness/fixtures/selfcheck/`): the cases of the engine
//!   oracles (`tests/engine/cases.rs`, and the quotation cases with the option
//!   `internal.parseQuotWithCurrentStage`, `tests/engine/quot.rs`) converted to a case file,
//!   plus [`EXTRAS`] for the extended case language (full names, mangled private names with and
//!   without ascription, `end=` with and without CRLF, several settings at once; since S0e
//!   character predicates of Lean's `Char`, of the grammar data and of a family, in a function
//!   of the token reader and in a helper, primes and guillemets in names, `end=` inside a
//!   character and inside `\r\n`); real Lean's
//!   output on the generated program is `cases.out` (`leanlock.sh 4000 lean-guarded.sh
//!   cases.lean`, both streams).
//!   * `selfcheck_files_are_current`: the stored case file is the conversion, the stored program
//!     the generator's output;
//!   * `selfcheck_lines_equal_the_engine_answers`: for every converted case, Lean's line through
//!     the generated program is the line of `engine_prims.out` / `quotations.out` (the
//!     generator's `runNative` runs a case as the engine oracles' `runCase` does);
//!   * `selfcheck_replays_real_lean`: every case through the harness gives Lean's line, except
//!     [`SELFCHECK_GAPS`];
//!   * `selfcheck_token_line`: the `T` line against `data/core.tokens.txt`.
//! * Planted faults of the harness (in-test, the expected outcome written before the first
//!   run): one changed `R` line gives exactly that case as different; one token removed from
//!   the `T` line changes cases; one changed byte of a stored program fails
//!   `program_is_current`; a `grammar=mathlib` case without `OXILEAN_GRAMMAR_ROOT` is skipped
//!   with its named message.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;
#[path = "native/harness/selftests/mod.rs"]
mod selftests;

use engine::cases::Ctx;
use harness::cases::{
    case_line, ctx_text, parse_cases, parse_ctx, NativeCase, NativeCtx, CASES_FILE, OUT_FILE,
    PROGRAM_FILE,
};
use harness::expr::{candidates, privates, resolve_name};
use harness::lean::{
    check_current, family_of_dir, import_line, imports, lean_string, name_term, program,
    program_with, signature_type, write_program, DEPRECATED_IMPORTS,
};
use harness::oracle::{
    core_tokens, input_context, parse_answers, replay, summarize, token_table, Outcome,
    SKIP_NO_GRAMMAR_ROOT,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::native::registry::FAMILIES;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The self-check's directory.
fn selfcheck_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("native")
        .join("harness")
        .join("fixtures")
        .join("selfcheck")
}

/// The option the quotation oracles' `Ctx::Stage` sets.
const STAGE_OPTION: &str = "internal.parseQuotWithCurrentStage";

/// The cases of the extended case language (id, expr, input, start, ctx).
pub const EXTRAS: &[(&str, &str, &str, usize, &str)] = &[
    ("x-full-ident", "Lean.Parser.ident", "foo.bar  baz", 0, "-"),
    ("x-root-ident", "_root_.Lean.Parser.ident", "foo.bar  baz", 0, "-"),
    ("x-full-app", "(Lean.Parser.many Lean.Parser.ident)", "a b 1", 0, "-"),
    (
        "x-private-signature",
        "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWs",
        "ab cd",
        0,
        "-",
    ),
    (
        "x-private-ascribed",
        "(_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWsOrDelim : Lean.Parser.Parser)",
        "ab)cd",
        0,
        "-",
    ),
    (
        "x-private-in-app",
        "(many1 _private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWs)",
        "ab cd",
        1,
        "-",
    ),
    ("x-end-mid", "(many ident)", "a b c", 0, "end=3"),
    ("x-end-crlf", "(many ident)", "a\r\nb c", 0, "end=4"),
    ("x-crlf", "(many ident)", "a\r\nb", 0, "-"),
    ("x-settings", "(categoryParser `term 0)", "f x", 0, "prec=1024;quot=1"),
    ("x-start-end", "ident", "  ab cd", 2, "saved=0;end=5"),
    // S0c1b: structure values (Verso's parameter types), through real Lean; on the Rust side
    // each ends as the counted outcome of a constant without a port ([`SELFCHECK_UNPORTED`]).
    (
        "x-verso-document-default",
        "Lean.Doc.Parser.documentFn {}",
        "a *b*\n",
        0,
        "-",
    ),
    (
        "x-verso-block-ctxt-all",
        "Lean.Doc.Parser.documentFn { topLevel := false, recordTrailing := true, maxDirective := some 3, docStartPosition := ⟨1, 2⟩, baseColumn := 2 }",
        "  # H\n\n  para *b*\n",
        2,
        "-",
    ),
    (
        "x-verso-inline-ctxt-all",
        "Lean.Doc.Parser.textFn { allowNewlines := false, boldDepth := some 1, emphDepth := none, inLink := true, tail := Lean.Doc.Parser.skipFn, baseColumn := 0 }",
        "ab *c*\nd",
        0,
        "-",
    ),
    (
        "x-verso-ascribed-ctor",
        "(Lean.Doc.Parser.listItemFn ({ maxDirective := none } : Lean.Doc.Parser.BlockCtxt) (.ordered .numDot))",
        "1. a\n",
        0,
        "-",
    ),
    // S0e. Character predicates: each predicate of Lean's `Char` through a function of the
    // token reader and through a helper (Verso's private `expectFn`), a predicate a family
    // declares (`Lean.Doc.Parser.isRefNameChar`) in both positions, a `Char → Bool` function
    // value of the grammar data in both positions. Primes in names (the private `atomicFn'`, a
    // primed constant of the grammar data). Guillemets in names. End positions inside a
    // character and inside `\r\n` (the parser reads up to the end of the input, so the end
    // position of the answer is the input context's).
    (
        "x-pred-digit-builtin",
        "(takeWhile1Fn Char.isDigit \"digit\")",
        "12a٣",
        0,
        "-",
    ),
    (
        "x-pred-alpha-builtin",
        "(takeWhileFn Char.isAlpha)",
        "abZé1",
        0,
        "-",
    ),
    (
        "x-pred-ws-builtin",
        "(takeWhileFn Char.isWhitespace)",
        " \t\n\u{c}x",
        0,
        "-",
    ),
    (
        "x-pred-digit-helper",
        "(_private.Lean.DocString.Parser.0.Lean.Doc.Parser.expectFn : (Char → Bool) → String → ParserFn) Char.isDigit \"digit\"",
        "7x",
        0,
        "-",
    ),
    (
        "x-pred-alpha-helper",
        "(_private.Lean.DocString.Parser.0.Lean.Doc.Parser.expectFn : (Char → Bool) → String → ParserFn) Char.isAlpha \"letter\"",
        "1",
        0,
        "-",
    ),
    (
        "x-pred-ws-helper",
        "(_private.Lean.DocString.Parser.0.Lean.Doc.Parser.expectFn : (Char → Bool) → String → ParserFn) Char.isWhitespace \"ws\"",
        "\tx",
        0,
        "-",
    ),
    (
        "x-pred-declared-builtin",
        "(satisfyFn Lean.Doc.Parser.isRefNameChar \"name char\")",
        "é",
        0,
        "-",
    ),
    (
        "x-pred-declared-builtin-stop",
        "(takeWhileFn Lean.Doc.Parser.isRefNameChar)",
        "ab^c",
        0,
        "-",
    ),
    (
        "x-pred-declared-helper",
        "(_private.Lean.DocString.Parser.0.Lean.Doc.Parser.expectFn : (Char → Bool) → String → ParserFn) Lean.Doc.Parser.isRefNameChar \"name char\"",
        "]",
        0,
        "-",
    ),
    (
        "x-pred-declared-helper-ok",
        "(_private.Lean.DocString.Parser.0.Lean.Doc.Parser.expectFn : (Char → Bool) → String → ParserFn) Lean.Doc.Parser.isRefNameChar \"name char\"",
        "é]",
        0,
        "-",
    ),
    (
        "x-pred-engine-value",
        "(takeWhile1Fn (_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.tagName.isTagNameChar : Char → Bool) \"tag name\")",
        "a-b c",
        0,
        "-",
    ),
    (
        "x-pred-engine-value-helper",
        "(_private.Lean.DocString.Parser.0.Lean.Doc.Parser.expectFn : (Char → Bool) → String → ParserFn) (_private.Lean.Data.Html.Syntax.0.Lean.Html.Syntax.attrName.isAttrNameFirstChar : Char → Bool) \"attribute name\"",
        "{x",
        0,
        "-",
    ),
    (
        "x-prime-private",
        "(_private.Lean.DocString.Parser.0.Lean.Doc.Parser.atomicFn' : ParserFn → ParserFn) (chFn 'a' false)",
        "ab",
        0,
        "-",
    ),
    (
        "x-prime-private-quote",
        "(_private.Lean.DocString.Parser.0.Lean.Doc.Parser.atomicFn' : ParserFn → ParserFn) (chFn '\\'' false)",
        "'x",
        0,
        "-",
    ),
    (
        "x-prime-const",
        "Lean.Parser.Term.byTactic'",
        "by rfl",
        0,
        "-",
    ),
    (
        "x-prime-open",
        "Term.byTactic'",
        "by rfl",
        0,
        "-",
    ),
    (
        "x-prime-in-app",
        "(many1 Lean.Parser.Term.byTactic')",
        "by rfl",
        0,
        "-",
    ),
    (
        "x-guillemet-html",
        "Lean.Html.Syntax.«html%»",
        "html%{}",
        0,
        "-",
    ),
    (
        "x-guillemet-full",
        "Lean.Parser.Command.«open»",
        "open Lean in",
        0,
        "-",
    ),
    (
        "x-end-in-char-2of2",
        "(takeUntilFn Char.isDigit)",
        "é€x",
        0,
        "end=1",
    ),
    (
        "x-end-char-boundary-2",
        "(takeUntilFn Char.isDigit)",
        "é€x",
        0,
        "end=2",
    ),
    (
        "x-end-in-char-2of3",
        "(takeUntilFn Char.isDigit)",
        "é€x",
        0,
        "end=3",
    ),
    (
        "x-end-in-char-3of3",
        "(takeUntilFn Char.isDigit)",
        "é€x",
        0,
        "end=4",
    ),
    (
        "x-end-char-boundary-5",
        "(takeUntilFn Char.isDigit)",
        "é€x",
        0,
        "end=5",
    ),
    (
        "x-end-in-char-line2",
        "(takeUntilFn Char.isDigit)",
        "ab\né€",
        0,
        "end=4",
    ),
    (
        "x-end-in-char-before-crlf",
        "(takeUntilFn Char.isDigit)",
        "é\r\nab€",
        0,
        "end=1",
    ),
    (
        "x-end-in-char-after-crlf",
        "(takeUntilFn Char.isDigit)",
        "a\r\n€b",
        0,
        "end=4",
    ),
    (
        "x-end-in-crlf",
        "(takeUntilFn Char.isDigit)",
        "a\r\nb",
        0,
        "end=2",
    ),
    (
        "x-end-after-crlf",
        "(takeUntilFn Char.isDigit)",
        "a\r\nb",
        0,
        "end=3",
    ),
    (
        "x-end-in-char-4byte-1",
        "(takeUntilFn Char.isDigit)",
        "🎉x",
        0,
        "end=1",
    ),
    (
        "x-end-in-char-4byte-3",
        "(takeUntilFn Char.isDigit)",
        "🎉x",
        0,
        "end=3",
    ),
    (
        "x-end-html-comment-4",
        "(takeUntilFn Char.isDigit)",
        "<!--é-->",
        0,
        "end=4",
    ),
    (
        "x-end-html-comment-5",
        "(takeUntilFn Char.isDigit)",
        "<!--é-->",
        0,
        "end=5",
    ),
    (
        "x-end-html-comment-6",
        "(takeUntilFn Char.isDigit)",
        "<!-- é -->",
        0,
        "end=6",
    ),
];

/// The self-check cases whose expression names a constant without a port on the Rust side
/// (S0c1b; the constant: the number of cases). Since the merge of the native family `verso`
/// (2026-12-08) none: the 14 cases before it named Verso's `documentFn` (2), the predicate
/// `isRefNameChar` (2, S0e), `listItemFn` (1), `textFn` (1), the private `atomicFn'` (2, S0e:
/// `x-prime-private`, `x-prime-private-quote`) and the private `expectFn` (6, S0e:
/// `x-pred-*-helper*`); the family declares each as a helper or ports it as a function map, and
/// the harness applies a function map to its argument, so every one of them gives Lean's line
/// (measured at the merge: 358 of 358 identical).
const SELFCHECK_UNPORTED: &[(&str, usize)] = &[];

/// The self-check cases that reach a native not ported (the engine oracles' `GAP_CASES`). Since
/// the merge of the native family `verso` (2026-12-08) none: `doc-verso` stopped at
/// `Lean.Parser.Command.versoCommentBody` until then. S0e: `x-guillemet-html`
/// (`Lean.Html.Syntax.«html%»`, `"html%" >> rawSymbol "{" >> content >> "}"`,
/// `Lean/Data/Html/Syntax.lean:653-655`) stopped at `rawSymbol` until the merge of `html`.
const SELFCHECK_GAPS: &[(&str, &str)] = &[];

fn native_ctx(ctx: Ctx) -> NativeCtx {
    let mut out = NativeCtx::default();
    match ctx {
        Ctx::None => {}
        Ctx::Prec(n) => out.prec = Some(n),
        Ctx::Saved(n) => out.saved = Some(n),
        Ctx::Forbid(tk) => out.forbid = Some(tk.to_owned()),
        Ctx::Quot(n) => out.quot = Some(n),
        Ctx::Stage(n) => {
            out.quot = Some(n);
            out.opts.push((STAGE_OPTION.to_owned(), true));
        }
        Ctx::Open(namespaces) => out.opens = namespaces.iter().map(|s| (*s).to_owned()).collect(),
    }
    out
}

fn from_engine(c: &engine::cases::Case) -> NativeCase {
    NativeCase {
        id: c.id.to_owned(),
        covers: c.prims.iter().map(|p| (*p).to_owned()).collect(),
        expr: c.expr.to_owned(),
        input: c.input.to_owned(),
        start: c.start,
        ctx: native_ctx(c.ctx),
        pending: c.pending,
        origin: format!("engine case {}", c.id),
        family: None,
    }
}

/// The converted engine cases: phase 3a/3b's all, the quotation cases with `Ctx::Stage` (their
/// environment is `import Lean` with the option; the others need the fixture's declarations).
fn engine_cases() -> Vec<NativeCase> {
    engine::cases::CASES
        .iter()
        .chain(
            engine::quot::CASES
                .iter()
                .filter(|c| matches!(c.ctx, Ctx::Stage(_))),
        )
        .map(from_engine)
        .collect()
}

fn extras() -> Vec<NativeCase> {
    EXTRAS
        .iter()
        .map(|(id, expr, input, start, ctx)| NativeCase {
            id: (*id).to_owned(),
            covers: vec!["harness".to_owned()],
            expr: (*expr).to_owned(),
            input: (*input).to_owned(),
            start: *start,
            ctx: parse_ctx(ctx).unwrap_or_else(|e| panic!("{id}: {e}")),
            pending: false,
            origin: format!("extra {id}"),
            family: None,
        })
        .collect()
}

fn selfcheck_cases() -> Vec<NativeCase> {
    let mut cases = engine_cases();
    cases.extend(extras());
    cases
}

fn selfcheck_tsv() -> String {
    let mut out = String::from("id\tcovers\texpr\tinput\tstart\tctx\tpending\n");
    for case in selfcheck_cases() {
        out.push_str(&case_line(&case).unwrap_or_else(|e| panic!("{e}")));
        out.push('\n');
    }
    out
}

fn selfcheck_program() -> String {
    program_with("the harness self-check", &["Lean"], &selfcheck_cases())
        .unwrap_or_else(|e| panic!("{e}"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The engine oracles' answers by id (phase 3a/3b and the quotation cases).
fn engine_answers() -> BTreeMap<String, String> {
    let mut out = engine::oracle::lean_lines();
    for line in include_str!("fixtures/engine/quotations.out").lines() {
        if line.starts_with("R\t") {
            let id = line.split('\t').nth(1).unwrap_or_default().to_owned();
            out.insert(id, line.to_owned());
        }
    }
    out
}

// --- the case files ----------------------------------------------------------------------

#[test]
fn case_files_read_back() {
    let cases = selfcheck_cases();
    let text = selfcheck_tsv();
    let back = parse_cases(CASES_FILE, &text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.len(), cases.len());
    for (a, b) in cases.iter().zip(&back) {
        assert_eq!(
            (&a.id, &a.covers, &a.expr, &a.input, a.start, &a.ctx, a.pending),
            (&b.id, &b.covers, &b.expr, &b.input, b.start, &b.ctx, b.pending)
        );
    }
    // Comments, empty lines, `-` and empty fields.
    let text = "# a comment\n\nc1\t\tident\t\"a\\r\\nb\"\t\t\t\nc2\tx,y\tident\t\"é\"\t0\t-\t-\n";
    let cases = parse_cases("t", text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(cases.len(), 2);
    assert_eq!(cases[0].input, "a\r\nb");
    assert_eq!((cases[0].start, cases[0].pending), (0, false));
    assert_eq!(cases[1].covers, vec!["x", "y"]);
    assert_eq!(cases[1].origin, "t:4");
}

#[test]
fn case_files_reject_what_they_cannot_mean() {
    for (text, what) in [
        ("c\tx\tident\t\"a\"\t0\t-\n", "6 fields"),
        ("c\tx\tident\ta\t0\t-\tfalse\n", "input not JSON"),
        ("c\tx\tident\t\"ab\"\t0\tend=3\tfalse\n", "end past the end"),
        (
            "c\tx\tident\t\"ab\"\t0\tprec=1;prec=2\tfalse\n",
            "prec twice",
        ),
        ("c\tx\tident\t\"ab\"\t0\tfoo=1\tfalse\n", "unknown setting"),
        (
            "c\tx\tident\t\"ab\"\t0\topt:a=1\tfalse\n",
            "option not Boolean",
        ),
        ("c\tx\tident\t\"ab\"\t0\t-\tyes\n", "pending not Boolean"),
        (
            "c\tx\tident\t\"ab\"\t0\t-\tfalse\nc\tx\tident\t\"ab\"\t0\t-\tfalse\n",
            "duplicate id",
        ),
    ] {
        let result = parse_cases("t", text).and_then(|cases| {
            harness::cases::check_unique(&cases)?;
            Ok(cases)
        });
        assert!(result.is_err(), "{what}: accepted");
    }
    // S0e: the refusal of an end past the input says why (Lean's `mkInputContext` takes a proof
    // that the end is within the text).
    let refused = parse_cases("t", "c\tx\tident\t\"ab\"\t0\tend=3\tfalse\n")
        .err()
        .unwrap_or_default();
    for part in [
        "t:1: end=3 is past the end of the input (2 bytes)",
        "`mkInputContext` takes a proof of `endPos ≤ input.rawEndPos`",
        "Lean/Parser/Extension.lean:530",
        "a start position past the end is allowed",
    ] {
        assert!(refused.contains(part), "{part:?} is not in {refused:?}");
    }
    assert!(parse_cases("t", "c\tx\tident\t\"ab\"\t0\tend=2\tfalse\n").is_ok());
    // A start position past the end of the input is a position like any other (Lean's
    // `setPos ⟨n⟩`; S0c2, the comment author's `cm-cb-start-beyond-end`).
    let beyond =
        parse_cases("t", "c\tx\tident\t\"ab\"\t10\t-\tfalse\n").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(beyond[0].start, 10);
}

#[test]
fn ctx_settings_read_back() {
    let text = "prec=10;quot=1;forbid=:=;saved=3;end=4;opt:doc.verso=true;opt:a.b=false;open=Lean.Parser;open=Lean;grammar=mathlib";
    let ctx = parse_ctx(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(ctx.prec, Some(10));
    assert_eq!(ctx.quot, Some(1));
    assert_eq!(ctx.forbid.as_deref(), Some(":="));
    assert_eq!((ctx.saved, ctx.end), (Some(3), Some(4)));
    assert_eq!(
        ctx.opts,
        vec![("doc.verso".to_owned(), true), ("a.b".to_owned(), false)]
    );
    assert_eq!(ctx.opens, vec!["Lean.Parser", "Lean"]);
    assert!(ctx.mathlib);
    assert_eq!(ctx_text(&ctx), text);
    assert_eq!(parse_ctx("-"), Ok(NativeCtx::default()));
    assert_eq!(ctx_text(&NativeCtx::default()), "-");
}

// --- the case language -------------------------------------------------------------------

#[test]
fn private_names_are_found_outside_literals() {
    let p = privates(
        "(f (_private.A.0.B.c : ParserFn → ParserFn) _private.A.0.B.c \"_private.X.0.y\" _private.D.0.e)",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        p.rust_text,
        "(f _private.A.0.B.c _private.A.0.B.c \"_private.X.0.y\" _private.D.0.e)"
    );
    assert_eq!(p.lean_text, "(f priv0 priv0 \"_private.X.0.y\" priv1)");
    assert_eq!(
        p.names,
        vec![
            (
                "_private.A.0.B.c".to_owned(),
                Some("ParserFn → ParserFn".to_owned())
            ),
            ("_private.D.0.e".to_owned(), None)
        ]
    );
    assert!(privates("((_private.A.0.b : T) (_private.A.0.b : U))").is_err());
    assert!(privates("(_private.A.0.b : (T)").is_err());
    let none = privates("(many ident)").unwrap_or_else(|e| panic!("{e}"));
    assert!(none.names.is_empty());
    assert_eq!(none.lean_text, "(many ident)");
}

#[test]
fn identifiers_resolve_as_under_open_lean_parser() {
    let c = engine::oracle::compiler();
    let r = |x: &str| resolve_name(c, x).unwrap_or_else(|e| panic!("{x}: {e}"));
    assert_eq!(r("ident").as_deref(), Some("Lean.Parser.ident"));
    assert_eq!(r("Lean.Parser.ident").as_deref(), Some("Lean.Parser.ident"));
    assert_eq!(
        r("_root_.Lean.Parser.ident").as_deref(),
        Some("Lean.Parser.ident")
    );
    assert_eq!(r("Parser.eoi").as_deref(), Some("Lean.Parser.eoi"));
    assert_eq!(
        r("Command.docComment").as_deref(),
        Some("Lean.Parser.Command.docComment")
    );
    assert_eq!(
        r("Lean.Parser.Command.docComment").as_deref(),
        Some("Lean.Parser.Command.docComment")
    );
    assert_eq!(
        r("_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWs").as_deref(),
        Some("_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWs")
    );
    assert_eq!(r("chFn").as_deref(), Some("Lean.Parser.chFn"));
    assert_eq!(r("notAConstantAnywhere"), None);
    assert_eq!(
        candidates("x.y"),
        vec!["x.y", "Lean.x.y", "Lean.Parser.x.y"]
    );
    // A wrapper def and a native of the registry evaluate to parsers.
    for x in [
        "Lean.Parser.Command.docComment",
        "Lean.Parser.Command.moduleDoc",
        "(Lean.Parser.Command.commentBody)",
    ] {
        let v = harness::expr::eval_text(c, x).unwrap_or_else(|e| panic!("{x}: {e}"));
        assert!(v.into_parser().is_ok(), "{x} is not a parser");
    }
}

// --- the generator -----------------------------------------------------------------------

#[test]
fn every_registry_family_has_imports() {
    for family in FAMILIES {
        let modules = imports(family.name).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(modules.first(), Some(&"Lean"), "{}", family.name);
    }
    assert!(imports("vquot").is_err());
}

/// A module that is deprecated at the pinned version is imported with Lean's mark and no other
/// module is: without the mark Lean's warning about the import stands among the answers of the
/// cases, where the replay compares every line that is no `R` or `T` line with the engine's
/// record (found in the first answers of the crossref family, 2026-12-08).
#[test]
fn a_deprecated_import_carries_leans_mark() {
    let mut marked = 0;
    for family in FAMILIES {
        let modules = imports(family.name).unwrap_or_else(|e| panic!("{e}"));
        let text = program(family.name, &[]).unwrap_or_else(|e| panic!("{e}"));
        for module in modules {
            let plain = format!("import {module}\n");
            let with_mark = format!("import {module} -- deprecated_module: ignore\n");
            if DEPRECATED_IMPORTS.contains(module) {
                marked += 1;
                assert!(text.contains(&with_mark), "{}: {module}", family.name);
                assert!(!text.contains(&plain), "{}: {module}", family.name);
            } else {
                assert!(text.contains(&plain), "{}: {module}", family.name);
                assert!(!text.contains(&with_mark), "{}: {module}", family.name);
            }
        }
        assert_eq!(
            text.matches("deprecated_module: ignore").count(),
            modules
                .iter()
                .filter(|m| DEPRECATED_IMPORTS.contains(*m))
                .count(),
            "{}",
            family.name
        );
    }
    // every listed module is imported by some family (a stale entry is an error), and the one
    // known today is the declaring module of `jsxText`
    assert_eq!(marked, DEPRECATED_IMPORTS.len());
    assert_eq!(import_line("Lean"), "import Lean\n");
    assert_eq!(
        import_line("ProofWidgets.Data.Html.Jsx"),
        "import ProofWidgets.Data.Html.Jsx -- deprecated_module: ignore\n"
    );
}

#[test]
fn the_family_of_a_directory() {
    let base = Path::new("x");
    assert_eq!(
        family_of_dir(&base.join("fixtures").join("native").join("comment")),
        Ok("comment".to_owned())
    );
    assert_eq!(
        family_of_dir(&base.join("w10-oracles").join("verso_quot").join("AQ1")),
        Ok("verso_quot".to_owned())
    );
    assert!(family_of_dir(&base.join("w10-oracles").join("A0")).is_err());
}

#[test]
fn lean_texts() {
    assert_eq!(
        lean_string("a\"b\\c\nd\te\rf\u{1}é"),
        "\"a\\\"b\\\\c\\nd\\te\\rf\\u0001é\""
    );
    let name = Name::from_display("_private.Lean.DocString.Parser.0.Lean.Doc.Parser.withTrailing")
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        name_term(&name),
        "(Name.mkStr (Name.mkStr (Name.mkStr (Name.mkStr (Name.mkNum (Name.mkStr (Name.mkStr \
         (Name.mkStr (Name.mkStr Name.anonymous \"_private\") \"Lean\") \"DocString\") \"Parser\") \
         0) \"Lean\") \"Doc\") \"Parser\") \"withTrailing\")"
    );
    assert_eq!(
        signature_type("_private.Lean.Parser.Basic.0.Lean.Parser.addQuotDepth"),
        Ok(Some(
            "(Int) → (Lean.Parser.Parser) → Lean.Parser.Parser".to_owned()
        ))
    );
    assert_eq!(
        signature_type("_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntilWs"),
        Ok(Some("Lean.Parser.Parser".to_owned()))
    );
    assert_eq!(signature_type("_private.A.0.notThere"), Ok(None));
}

#[test]
fn program_shape() {
    let cases = parse_cases(
        "t",
        "a\t\t(_private.A.0.b : ParserFn → ParserFn) (takeWhileFn Char.isAlpha)\t\"x\"\t0\tend=1;opt:doc.verso=true;open=Lean\ttrue\n\
         b\t\tident\t\"y\\r\\n\"\t0\tprec=5;forbid=:=\tfalse\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let text = program("toml", &cases).unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains("import Lean\nimport Lake.Toml\nopen Lean Parser\n"));
    assert!(text.contains("def hexDigit"));
    assert!(text.contains("class ToFn"));
    assert!(!text.contains("def runCase "));
    assert!(text.contains("#eval printTokens\n"));
    assert!(text.contains("unsafe def nativeCase0 : Elab.Command.CommandElabM Unit := do"));
    assert!(text.contains("let priv0 ← match env.evalConst (ParserFn → ParserFn) {} "));
    assert!(text.contains(
        "runNative \"a\" (ToFn.toFn (priv0 (takeWhileFn Char.isAlpha))) \"x\" 0 (some 1) true \
         (({} : Options).setBool `doc.verso true) ([`Lean] : List Name)"
    ));
    assert!(text.contains("#eval nativeCase0\n"));
    assert!(text.contains(
        "#eval runNative \"b\" (adaptCacheableContextFn (fun c => { c with prec := 5, \
         forbiddenTks := #[\":=\"] }) (ToFn.toFn (ident))) \"y\\r\\n\" 0 none false ({} : \
         Options) ([] : List Name)\n"
    ));
    assert_eq!(
        program("toml", &cases),
        Ok(text),
        "the generator is deterministic"
    );
    // A private name with neither ascription nor signature is a named error.
    let bad = parse_cases("t", "a\t\t_private.A.0.b\t\"x\"\t0\t-\tfalse\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let err = program("comment", &bad).err().unwrap_or_default();
    assert!(err.contains("write its type as an ascription"), "{err}");
}

#[test]
#[ignore = "writes cases.lean into OXILEAN_NATIVE_CASES (oracle authors, from the release binary)"]
fn native_program_writes() {
    let dir = PathBuf::from(common::required_var("OXILEAN_NATIVE_CASES"));
    let path = write_program(&dir).unwrap_or_else(|e| panic!("{e}"));
    let cases = harness::cases::read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    eprintln!(
        "written: {} ({} cases, family {})",
        path.display(),
        cases.len(),
        family_of_dir(&dir).unwrap_or_default()
    );
}

/// The step directories of every family directory of `tests/fixtures/native/`
/// (`<family>/<author step>/` with a case file; a case file directly in a family directory is
/// an error of [`harness::steps::step_dirs`]).
fn fixture_steps() -> Vec<PathBuf> {
    let root = common::fixtures_dir().join("native");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut families: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    families.sort();
    families
        .iter()
        .flat_map(|f| harness::steps::step_dirs(f).unwrap_or_else(|e| panic!("{e}")))
        .collect()
}

#[test]
fn fixture_programs_are_current() {
    let dirs = fixture_steps();
    for dir in &dirs {
        check_current(dir).unwrap_or_else(|e| panic!("{e}"));
    }
    eprintln!(
        "native fixture step directories with a current program: {}",
        dirs.len()
    );
}

// --- the self-check against real Lean ------------------------------------------------------

#[test]
#[ignore = "writes the self-check's cases.tsv and cases.lean into OXILEAN_SYNTAX_OUT"]
fn selfcheck_writes() {
    let dir = PathBuf::from(common::required_var("OXILEAN_SYNTAX_OUT"));
    for (name, text) in [
        (CASES_FILE, selfcheck_tsv()),
        (PROGRAM_FILE, selfcheck_program()),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        eprintln!("written: {}", path.display());
    }
}

#[test]
fn selfcheck_files_are_current() {
    let dir = selfcheck_dir();
    assert!(
        read(&dir.join(CASES_FILE)) == selfcheck_tsv(),
        "the self-check's cases.tsv is not the conversion (run selfcheck_writes)"
    );
    assert!(
        read(&dir.join(PROGRAM_FILE)) == selfcheck_program(),
        "the self-check's cases.lean is not the generator's output (run selfcheck_writes)"
    );
}

fn selfcheck_answers() -> harness::oracle::Answers {
    parse_answers(&read(&selfcheck_dir().join(OUT_FILE))).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn selfcheck_lines_equal_the_engine_answers() {
    let answers = selfcheck_answers();
    let engine = engine_answers();
    let mut compared = 0usize;
    let mut differ = Vec::new();
    for case in engine_cases() {
        let ours = answers.lines.get(&case.id);
        let want = engine.get(&case.id);
        compared += 1;
        if ours != want {
            differ.push(case.id.clone());
        }
    }
    eprintln!("self-check lines compared with the engine oracles: {compared}");
    assert!(
        differ.is_empty(),
        "lines differ from the engine oracles: {differ:?}"
    );
    assert_eq!(
        answers.lines.len(),
        selfcheck_cases().len(),
        "one R line per case"
    );
}

#[test]
fn selfcheck_replays_real_lean() {
    let answers = selfcheck_answers();
    let cases = selfcheck_cases();
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let s = summarize(&results);
    eprintln!(
        "self-check: {} cases, {} identical, {} gaps, {} different, {} broken, skipped {:?}",
        cases.len(),
        s.identical,
        s.gaps.len(),
        s.different.len(),
        s.broken.len(),
        s.skipped
    );
    assert!(s.broken.is_empty(), "{}", s.broken.join("\n"));
    assert!(s.different.is_empty(), "{}", s.different.join("\n"));
    let want: BTreeMap<String, (String, Option<String>)> = SELFCHECK_GAPS
        .iter()
        .map(|(id, name)| ((*id).to_owned(), ((*name).to_owned(), None)))
        .collect();
    assert_eq!(s.gaps, want);
    let unported: BTreeMap<String, usize> = SELFCHECK_UNPORTED
        .iter()
        .map(|(name, n)| ((*name).to_owned(), *n))
        .collect();
    assert_eq!(s.unported, unported);
    assert_eq!(
        s.identical + s.gaps.len() + s.unported.values().sum::<usize>(),
        cases.len()
    );
    let lines =
        harness::oracle::stderr_agrees(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("self-check: {lines} lines of standard error and traces agree");
}

#[test]
fn selfcheck_token_line() {
    let answers = selfcheck_answers();
    let lean: BTreeSet<&str> = answers
        .tokens
        .as_ref()
        .expect("the self-check's output has a T line")
        .iter()
        .map(String::as_str)
        .collect();
    let core: BTreeSet<&str> = oxilean_syntax::grammar::embedded::CORE_TOKENS
        .lines()
        .filter(|l| !l.is_empty())
        .collect();
    let only_lean: Vec<&str> = lean.difference(&core).copied().collect();
    let only_core: Vec<&str> = core.difference(&lean).copied().collect();
    eprintln!(
        "T line: {} tokens; core.tokens.txt: {}; only in T: {only_lean:?}; only in core: \
         {only_core:?}",
        lean.len(),
        core.len()
    );
    // Measured at the first run (2026-12-08) and explained from Lean's sources, not from the
    // code under test: `with_annotate_term` is a `scoped syntax` of the namespace `Lean`
    // (`Init/Notation.lean:618`), active in the program because of its `open Lean Parser`;
    // the shipped table lists the tokens of Lean and Lake without opened scopes, and the
    // program imports `Lean` only, so Lake's two tokens are not in its table
    // (`Lake/Util/OpaqueType.lean`). This is why the replay takes the `T` line's table.
    assert_eq!(only_lean, vec!["with_annotate_term"]);
    assert_eq!(only_core, vec!["hydrate_opaque_type", "nonempty_type"]);
    let tokens = answers.tokens.as_ref().map(Vec::len).unwrap_or_default();
    assert_eq!(tokens, lean.len(), "every token once");
}

#[test]
fn crlf_and_end_follow_mk_input_context() {
    let case = |input: &str, end: Option<usize>| NativeCase {
        id: "c".to_owned(),
        covers: Vec::new(),
        expr: "ident".to_owned(),
        input: input.to_owned(),
        start: 0,
        ctx: NativeCtx {
            end,
            ..NativeCtx::default()
        },
        pending: false,
        origin: "t".to_owned(),
        family: None,
    };
    let ictx = input_context(&case("a\r\nb c", Some(4)));
    assert_eq!(ictx.input_string(), "a\nb c");
    assert_eq!(ictx.end_pos().byte_idx(), 3);
    let ictx = input_context(&case("a\r\nb\r", None));
    assert_eq!(ictx.input_string(), "a\nb\r");
    assert_eq!(ictx.end_pos().byte_idx(), 4);
    let ictx = input_context(&case("abc", Some(1)));
    assert_eq!(ictx.end_pos().byte_idx(), 1);
    // S0e: an end inside a character. `FileMap.toPosition` walks the line character by
    // character and never stands on such a position, so its column counts up to the end of the
    // text, and `ofPosition` gives the end of the whole text (`Lean/Data/Position.lean:74-97`;
    // real Lean's answers are the self-check cases `x-end-*`). An end on a boundary stays.
    for (input, end, want) in [
        ("é€x", 1, 6),
        ("é€x", 2, 2),
        ("é€x", 3, 6),
        ("é€x", 4, 6),
        ("é€x", 5, 5),
        ("ab\né€", 4, 8),
        ("é\r\nab€", 1, 8),
        ("a\r\n€b", 4, 6),
        ("a\r\nb", 2, 2),
        ("a\r\nb", 3, 2),
        ("🎉x", 1, 5),
        ("🎉x", 3, 5),
    ] {
        let ictx = input_context(&case(input, Some(end)));
        assert_eq!(ictx.end_pos().byte_idx(), want, "{input:?} end={end}");
    }
}

// --- planted faults of the harness --------------------------------------------------------

/// Expected (written before the first run, 09:48): the 15 self-check cases `x-end-*` of S0e are
/// identical to real Lean; with the end position taken as given
/// ([`harness::oracle::END_AS_GIVEN`]: no way through line and column) the 11 whose end is
/// inside a character or after `\r\n` differ, and the 4 whose end is on a boundary that the
/// line ends do not move stay identical. Found on the first run: two older cases have the same
/// prefix (`x-end-mid`, `x-end-crlf` of S0c1); the expectation for them was written before the
/// second run: `x-end-crlf` (end 4 after `\r\n`, Lean's 3) differs with the fault, `x-end-mid`
/// (no line end before it) stays identical: 17 cases, 12 different, 5 identical.
#[test]
fn planted_end_as_given_is_caught() {
    let cases: Vec<NativeCase> = selfcheck_cases()
        .into_iter()
        .filter(|c| c.id.starts_with("x-end-"))
        .collect();
    assert_eq!(cases.len(), 17);
    let answers = selfcheck_answers();
    let by_outcome = |results: &[(&NativeCase, Outcome)]| -> (usize, Vec<String>) {
        (
            results
                .iter()
                .filter(|(_, o)| *o == Outcome::Identical)
                .count(),
            results
                .iter()
                .filter(|(_, o)| matches!(o, Outcome::Different(..)))
                .map(|(c, _)| c.id.clone())
                .collect(),
        )
    };
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(by_outcome(&results), (17, Vec::new()));
    harness::oracle::END_AS_GIVEN.with(|f| f.set(true));
    let faulty = replay(&cases, &answers, None);
    harness::oracle::END_AS_GIVEN.with(|f| f.set(false));
    let faulty = faulty.unwrap_or_else(|e| panic!("{e}"));
    let (identical, different) = by_outcome(&faulty);
    assert_eq!(
        different,
        [
            "x-end-crlf",
            "x-end-in-char-2of2",
            "x-end-in-char-2of3",
            "x-end-in-char-3of3",
            "x-end-in-char-line2",
            "x-end-in-char-before-crlf",
            "x-end-in-char-after-crlf",
            "x-end-after-crlf",
            "x-end-in-char-4byte-1",
            "x-end-in-char-4byte-3",
            "x-end-html-comment-5",
            "x-end-html-comment-6",
        ]
    );
    assert_eq!(identical, 5);
}

/// Expected (written before the first run): changing the stored `R` line of `sym-ok` makes
/// exactly that case different.
#[test]
fn planted_changed_answer_is_caught() {
    let mut answers = selfcheck_answers();
    let line = answers.lines.get("sym-ok").cloned().unwrap_or_default();
    answers
        .lines
        .insert("sym-ok".to_owned(), line.replacen("\tok\t", "\terror\t", 1));
    let cases = selfcheck_cases();
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let different: Vec<&str> = results
        .iter()
        .filter(|(_, o)| matches!(o, Outcome::Different(..)))
        .map(|(c, _)| c.id.as_str())
        .collect();
    assert_eq!(different, vec!["sym-ok"]);
}

/// Expected (written before the first run): without the token `(` in the `T` line, the cases
/// that read `(` as a symbol (`sym-ok` among them) change.
#[test]
fn planted_token_missing_from_the_t_line_is_caught() {
    let mut answers = selfcheck_answers();
    if let Some(tokens) = answers.tokens.as_mut() {
        tokens.retain(|t| t != "(");
    }
    let cases = selfcheck_cases();
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let different: BTreeSet<&str> = results
        .iter()
        .filter(|(_, o)| !matches!(o, Outcome::Identical | Outcome::Gap(..)))
        .map(|(c, _)| c.id.as_str())
        .collect();
    eprintln!("cases changed without the token `(`: {}", different.len());
    assert!(different.contains("sym-ok"), "{different:?}");
}

/// Expected (written before the first run): one changed byte of a stored program fails
/// `program_is_current`; the unchanged copy passes.
#[test]
fn planted_stale_program_is_caught() {
    let dir = std::env::temp_dir()
        .join(format!("oxilean-native-harness-{}", std::process::id()))
        .join("comment");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    std::fs::write(
        dir.join(CASES_FILE),
        "a\t\tident\t\"x\"\t0\t-\tfalse\nb\t\t(many ident)\t\"x y\"\t0\tend=1\tfalse\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let path = write_program(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check_current(&dir), Ok(()));
    let text = read(&path).replacen("(some 1)", "(some 2)", 1);
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));
    assert!(check_current(&dir).is_err(), "a changed program passed");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap_or(&dir));
}

/// A `grammar=mathlib` case without `OXILEAN_GRAMMAR_ROOT` is skipped with the named message
/// (with the variable it is evaluated over the Mathlib layer).
#[test]
fn mathlib_cases_skip_without_the_grammar_root() {
    if std::env::var_os(grammar::ENV_GRAMMAR_ROOT).is_some() {
        eprintln!("skipped: {} is set", grammar::ENV_GRAMMAR_ROOT);
        return;
    }
    let cases = parse_cases(
        "t",
        "m\t\tMathlib.Tactic.superscript\t\"x\"\t0\tgrammar=mathlib\tfalse\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let answers = harness::oracle::Answers::default();
    let results = replay(&cases, &answers, Some(&core_tokens())).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        results[0].1,
        Outcome::Skipped(SKIP_NO_GRAMMAR_ROOT.to_owned())
    );
    assert!(
        replay(&cases, &answers, None).is_err(),
        "no T line and no fallback"
    );
    let _ = token_table(["a"]);
}
