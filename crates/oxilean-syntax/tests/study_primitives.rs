//! Class D of the fixtures of task 1.5 (`tests/fixtures/study/{g02,x03}_primitives`): Lean's
//! parser functions called directly (`ParserFn.run` on a fresh state, the environment's token
//! table, empty options), ported by hand where the port has the function today. Each case names
//! the message of `messages.jsonl` it reproduces; the expected text is read from that file, so
//! the oracle stays Lean's output, and the case prints its result in the harness's own format
//! (`showState` of g02, `vShow` of x03).
//!
//! Ported now (token reader and parser information):
//!
//! * `identEq` (`token::leaves::ident_eq_fn`): g02 lines 19-25, 27; x03 I1-I5, I7, I8;
//! * `ident` with forbidden tokens (`ident_fn` under `adapt_cacheable_context_fn`): g02 lines 28, 66;
//! * the information of `identEq` and `withFn` (`grammar::native_info`): g02 lines 31, 59; x03 W1.
//!
//! * the engine's primitives of phase 3a (`tests/engine/expr.rs`, compiled by the engine
//!   algebra): `<|>` (g02 30, x03 I6), `>>` (x03 I10, g02 49, 61), `setLhsPrec` (g02 44, 45,
//!   x03 L1), `checkPrec` (g02 64-65, x03 A3-A4), `checkColGt` / `checkColGe` with a saved
//!   position (g02 67-68, x03 A5-A6). Their behaviour is also covered, with full states, by
//!   the engine oracles (`tests/engine_oracle.rs`).
//!
//! * phase 3d (`the_class_d_lines_of_phase_3d`): the stacks are printed as the harnesses print
//!   them, with Lean's syntax formatter (`formatStx`, `oxilean_syntax::format`): `ident` with
//!   antiquotations (x03 I9, A1, A2, the latter two through `adaptCacheableContext`),
//!   `leadingNode` / `trailingNode` (g02 46-47, x03 L2-L3), `withFn` (g02 60, x03 W2-W3), and
//!   the recovery of `declId` through `Command.skipUntil` in the command category of the
//!   toolchain environment (g02 53-56, x03 S1-S6). Planted faults
//!   (`fault_class_d_lines_of_phase_3d`, feature `instrument-faults`): `withFn` dropping its
//!   function breaks g02 60 and x03 W3, the formatter ignoring the width the 10 states with line
//!   breaks, each exactly.
//!
//! Waiting, case by case (the phase of the plan that brings the function):
//!
//! * phase 3b, `runParserCategory` through a `syntax` rule (g02 36);
//! * phase 4, the command side: the generated kind names of `syntax`/`macro_rules` (x03 C7).

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "study/mod.rs"]
mod study;

use oxilean_syntax::engine::fnmap::{adapt_cacheable_context, with_fn_fn};
use oxilean_syntax::format::syntax_to_string;
use oxilean_syntax::grammar::{embedded, native_info, Value};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    adapt_cacheable_context_fn, run_parser_fn, CacheableParserContext, EmptyEnv, FirstTokens,
    InputContext, ParserContext, ParserFn, ParserInfo, ParserModuleContext, ParserState,
};
use oxilean_syntax::syntax::{BytePos, Syntax};
use oxilean_syntax::token::leaves::{ident_eq_fn, ident_fn};
use oxilean_syntax::token::{Token, TokenTable};
use std::sync::Arc;

/// The token table of the toolchain (what `import Lean` gives, as far as these inputs reach).
fn table() -> TokenTable {
    let mut t = TokenTable::new();
    for tk in embedded::CORE_TOKENS.lines().filter(|l| !l.is_empty()) {
        t.insert(tk);
    }
    t
}

/// The two harnesses' formats.
#[derive(Clone, Copy)]
enum Harness {
    /// g02 `showState`: `OK` / `ERROR «…»`, `recovered=`.
    G02,
    /// x03 `vShow`: `OK` / `ERR «…»`, `rec=`.
    X03,
}

/// A stack element as the harnesses print it: `toString (stx.formatStx none false)`, Lean's
/// syntax formatter at width 120 (phase 3d; before it the nodes were not printed).
fn show_stx(stx: &Syntax) -> String {
    syntax_to_string(stx)
}

/// Runs `p` on `input` as the harnesses do and prints the state in their format.
fn run(h: Harness, p: &ParserFn, input: &str) -> String {
    run_in(h, p, input, ParserModuleContext::new(Arc::new(EmptyEnv)))
}

/// [`run`] in the module context `module` (phase 3d: the toolchain environment for the lines
/// that reach a category, as the harnesses' `{ env, options := {} }`).
fn run_in(h: Harness, p: &ParserFn, input: &str, module: ParserModuleContext) -> String {
    let mut s = ParserState::new(input, BytePos::ZERO);
    let file = match h {
        Harness::G02 => "<input>",
        Harness::X03 => "<v>",
    };
    run_parser_fn(p, InputContext::new(input, file), module, table(), &mut s);
    let err = match (&s.error_msg, h) {
        (None, _) => "OK".to_owned(),
        (Some(e), Harness::G02) => format!("ERROR «{e}»"),
        (Some(e), Harness::X03) => format!("ERR «{e}»"),
    };
    let stack: Vec<String> = s.stx_stack.as_slice().iter().map(show_stx).collect();
    let rec = match h {
        Harness::G02 => "recovered",
        Harness::X03 => "rec",
    };
    format!(
        "{err} pos={} lhsPrec={} {rec}={} stack=[{}]",
        s.pos.byte_idx(),
        s.lhs_prec,
        s.recovered_errors.len(),
        stack.join(", ")
    )
}

/// The message of `messages.jsonl` of `id` at `line` (the only one on that line).
fn message(id: &str, line: usize) -> String {
    let f = study::load_all()
        .into_iter()
        .find(|f| f.row.id == id)
        .unwrap_or_else(|| panic!("{id} is a fixture"));
    let mut on_line = f.messages.iter().filter(|m| m.pos.line == line);
    let m = on_line
        .next()
        .unwrap_or_else(|| panic!("{id}: no message on line {line}"));
    assert!(
        on_line.next().is_none(),
        "{id}: several messages on line {line}"
    );
    m.data.clone()
}

/// Checks a `«input» => state` message (g02) or `TAG «input» => state` (x03).
fn check(h: Harness, id: &str, line: usize, p: &ParserFn, input: &str) {
    check_with(id, line, input, run(h, p, input));
}

/// [`check`] in the toolchain environment of the engine oracles (phase 3d).
fn check_in_toolchain(h: Harness, id: &str, line: usize, p: &ParserFn, input: &str) {
    let module = ParserModuleContext::new(Arc::new(engine::oracle::env().env.clone()));
    check_with(id, line, input, run_in(h, p, input, module));
}

/// The state `ours` against the message of `id` at `line` for `input`.
fn check_with(id: &str, line: usize, input: &str, ours: String) {
    let want = message(id, line);
    let (head, state) = want.split_once(" => ").expect("a `=>` in the message");
    assert!(
        head.ends_with(&format!("«{input}»")),
        "{id}:{line}: input {head:?}"
    );
    assert_eq!(ours, state, "{id}:{line} «{input}»");
}

fn ident_eq(name: &str) -> ParserFn {
    ident_eq_fn(Name::from_display(name).expect("a name"))
}

fn with_cacheable(
    f: impl Fn(&CacheableParserContext) -> CacheableParserContext + Send + Sync + 'static,
    p: ParserFn,
) -> ParserFn {
    adapt_cacheable_context_fn(f, p)
}

fn forbidden(tk: &str, p: ParserFn) -> ParserFn {
    let tks: Arc<[Token]> = Arc::from(vec![Token::from(tk)]);
    with_cacheable(
        move |c| CacheableParserContext {
            forbidden_tks: tks.clone(),
            ..c.clone()
        },
        p,
    )
}

fn ident() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| ident_fn(c, s))
}

#[test]
fn ident_eq_compares_the_name_not_the_text() {
    let g = Harness::G02;
    check(g, "g02_primitives", 19, &ident_eq("foo"), "foo");
    check(g, "g02_primitives", 20, &ident_eq("foo"), "bar");
    check(g, "g02_primitives", 21, &ident_eq("foo"), "«foo»");
    check(g, "g02_primitives", 22, &ident_eq("foo"), "foo.bar");
    check(g, "g02_primitives", 23, &ident_eq("foo"), "(x)");
    check(g, "g02_primitives", 24, &ident_eq("foo"), "def");
    check(g, "g02_primitives", 25, &ident_eq("foo.bar"), "foo.bar");
    let x = Harness::X03;
    // I1: `foo.«bar»` is the name `foo.bar` and ends at byte 11.
    check(x, "x03_primitives", 16, &ident_eq("foo.bar"), "foo.«bar»");
    check(x, "x03_primitives", 17, &ident_eq("foo"), "«fo o»");
    // I3: the trailing trivia are read (the position is 5).
    check(x, "x03_primitives", 18, &ident_eq("foo"), "foo  ");
    // I4: a keyword is not an identifier.
    check(x, "x03_primitives", 19, &ident_eq("fun"), "fun");
    // I5: `x.foo` is one identifier.
    check(x, "x03_primitives", 20, &ident_eq("foo"), "x.foo");
}

#[test]
fn ident_eq_ignores_forbidden_tokens_and_quotation_depth() {
    check(
        Harness::G02,
        "g02_primitives",
        27,
        &forbidden("zzq", ident_eq("zzq")),
        "zzq",
    );
    check(
        Harness::X03,
        "x03_primitives",
        22,
        &forbidden("foo", ident_eq("foo")),
        "foo",
    );
    // I8 `incQuotDepth (identEq foo)` on `$x`: no antiquotation, `$` is a token.
    let inc = with_cacheable(
        |c| CacheableParserContext {
            quot_depth: c.quot_depth + 1,
            ..c.clone()
        },
        ident_eq("foo"),
    );
    check(Harness::X03, "x03_primitives", 23, &inc, "$x");
}

#[test]
fn ident_refuses_a_forbidden_token() {
    check(
        Harness::G02,
        "g02_primitives",
        28,
        &forbidden("zzq", ident()),
        "zzq",
    );
    check(
        Harness::G02,
        "g02_primitives",
        66,
        &forbidden("foo", ident()),
        "foo",
    );
}

fn first_tokens_text(info: &ParserInfo) -> String {
    match &info.first_tokens {
        FirstTokens::Tokens(t) => format!(
            "[{}]",
            t.iter()
                .map(|t| t.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => format!("{other:?}"),
    }
}

#[test]
fn the_information_of_ident_eq_and_with_fn() {
    let name = |t: &str| Name::from_display(t).expect("a name");
    let ident_eq: ParserInfo =
        native_info::<ParserInfo>(&name("Lean.Parser.identEq"), &[Value::Name(name("foo"))])
            .expect("identEq has information");
    assert_eq!(
        message("g02_primitives", 31),
        format!(
            "identEq firstTokens: {} ; collectTokens: [{}]",
            first_tokens_text(&ident_eq),
            ident_eq
                .tokens()
                .iter()
                .map(|t| t.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    );
    // `withFn f p` keeps `p.info` (g02 59 with `symbol "("`, x03 W1 with `symbol "(" >> symbol ")"`).
    let open = ParserInfo::symbol("(");
    let with_fn = |p: &ParserInfo| -> ParserInfo {
        native_info::<ParserInfo>(
            &name("Lean.Parser.withFn"),
            &[
                Value::NativeFn(Arc::from("Lean.Parser.atomicFn")),
                Value::Parser(p.clone()),
            ],
        )
        .expect("withFn has information")
    };
    assert_eq!(
        message("g02_primitives", 59),
        format!(
            "withFn keeps info: {} vs {}",
            first_tokens_text(&with_fn(&open)),
            first_tokens_text(&open)
        )
    );
    let seq = ParserInfo::andthen(&open, &ParserInfo::symbol(")"));
    assert_eq!(
        message("x03_primitives", 41),
        format!(
            "W1 {} vs {}",
            first_tokens_text(&with_fn(&seq)),
            first_tokens_text(&seq)
        )
    );
    assert_eq!(with_fn(&seq).tokens(), seq.tokens());
}

/// A parser of the engine (phase 3a), written in the case language of the engine oracles
/// (`tests/engine/expr.rs`) and compiled from the toolchain grammar by the engine algebra.
fn engine_parser(text: &str) -> ParserFn {
    let expr = engine::expr::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    engine::expr::eval(engine::oracle::compiler(), &expr)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .into_parser()
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .func
}

fn prec(n: u32, p: ParserFn) -> ParserFn {
    with_cacheable(
        move |c| CacheableParserContext {
            prec: n,
            ..c.clone()
        },
        p,
    )
}

fn saved(n: Option<usize>, p: ParserFn) -> ParserFn {
    with_cacheable(
        move |c| CacheableParserContext {
            saved_pos: n.map(BytePos::new),
            ..c.clone()
        },
        p,
    )
}

/// The cases of class D the engine of phase 3a reaches whose stacks hold no node (the harnesses
/// print nodes with Lean's syntax formatter): `<|>`, `>>`, `setLhsPrec` (also on a pending
/// error), `checkPrec`, `checkColGt` / `checkColGe` with a saved position.
#[test]
fn the_engine_primitives_of_class_d() {
    let g = Harness::G02;
    let x = Harness::X03;
    let paren_col_gt = "(andthen (symbol \"(\") (andthen (checkColGt \"checkColGt\") ident))";
    let paren_col_ge = "(andthen (symbol \"(\") (andthen (checkColGe \"checkColGe\") ident))";
    check(
        g,
        "g02_primitives",
        30,
        &engine_parser("(orelse (identEq `foo) (identEq `bar))"),
        "bar",
    );
    check(
        g,
        "g02_primitives",
        44,
        &engine_parser("(setLhsPrec 77)"),
        "(",
    );
    check(
        g,
        "g02_primitives",
        49,
        &engine_parser("(andthen (symbol \")\") (setLhsPrec 55))"),
        "(",
    );
    check(
        g,
        "g02_primitives",
        61,
        &engine_parser("(andthen (symbol \"(\") (symbol \")\"))"),
        "( ]",
    );
    check(
        g,
        "g02_primitives",
        64,
        &prec(100, engine_parser("(checkPrec 50)")),
        "(",
    );
    check(
        g,
        "g02_primitives",
        65,
        &prec(10, engine_parser("(checkPrec 50)")),
        "(",
    );
    check(
        g,
        "g02_primitives",
        67,
        &saved(Some(0), engine_parser(paren_col_gt)),
        "(\nfoo",
    );
    check(
        g,
        "g02_primitives",
        68,
        &saved(None, engine_parser(paren_col_gt)),
        "(\nfoo",
    );
    check(
        x,
        "x03_primitives",
        21,
        &engine_parser("(orelse (identEq `foo) ident)"),
        "bar",
    );
    check(
        x,
        "x03_primitives",
        25,
        &engine_parser("(andthen (identEq `foo) (identEq `foo))"),
        "foo foo",
    );
    check(
        x,
        "x03_primitives",
        28,
        &engine_parser("(andthen (setLhsPrec 5) (setLhsPrec 9))"),
        "x",
    );
    check(
        x,
        "x03_primitives",
        48,
        &prec(51, engine_parser("(checkPrec 51)")),
        "x",
    );
    check(
        x,
        "x03_primitives",
        49,
        &prec(52, engine_parser("(checkPrec 51)")),
        "x",
    );
    check(
        x,
        "x03_primitives",
        50,
        &saved(Some(1), engine_parser(paren_col_ge)),
        "(\nfoo",
    );
    check(
        x,
        "x03_primitives",
        51,
        &saved(Some(0), engine_parser(paren_col_ge)),
        "(\nfoo",
    );
}

/// g02 line 45: `setLhsPrecFn 77` on a state with a pending error leaves `lhsPrec` alone.
#[test]
fn set_lhs_prec_on_a_pending_error() {
    let want = message("g02_primitives", 45);
    let (_, state) = want.split_once(" => ").expect("a `=>` in the message");
    let p = engine_parser("(setLhsPrec 77)");
    let mut s = ParserState::new("(", BytePos::ZERO);
    s.mk_unexpected_error("pending error", Vec::new(), true);
    run_parser_fn(
        &p,
        InputContext::new("(", "<input>"),
        ParserModuleContext::new(Arc::new(EmptyEnv)),
        table(),
        &mut s,
    );
    let stack: Vec<String> = s.stx_stack.as_slice().iter().map(show_stx).collect();
    let err = s
        .error_msg
        .as_ref()
        .map_or_else(|| "OK".to_owned(), |e| format!("ERROR «{e}»"));
    assert_eq!(
        format!(
            "{err} pos={} lhsPrec={} recovered={} stack=[{}]",
            s.pos.byte_idx(),
            s.lhs_prec,
            s.recovered_errors.len(),
            stack.join(", ")
        ),
        state
    );
}

/// A parser of the engine as a whole parser (information and function), in the case language.
fn engine_parser_full(text: &str) -> oxilean_syntax::parser::Parser {
    let expr = engine::expr::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    engine::expr::eval(engine::oracle::compiler(), &expr)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .into_parser()
        .unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// One line of class D: the harness, the fixture, the line of its message, the parser, the input.
type Line = (Harness, &'static str, usize, ParserFn, &'static str);

/// Phase 3d: the lines of class D whose stacks hold nodes (printed with Lean's formatter),
/// `withFn` and `adaptCacheableContext`, and the recovery of `declId` in the command category
/// (the lines of [`the_class_d_lines_of_phase_3d`] and of its planted faults).
fn class_d_lines_of_phase_3d() -> Vec<Line> {
    let g = Harness::G02;
    let x = Harness::X03;
    let mut lines: Vec<Line> = Vec::new();
    // `leadingNode` / `trailingNode`.
    let lead = engine_parser("(leadingNode `k 33 (symbol \"(\"))");
    lines.push((g, "g02_primitives", 46, lead.clone(), "("));
    lines.push((g, "g02_primitives", 47, lead, ")"));
    lines.push((
        x,
        "x03_primitives",
        29,
        engine_parser("(trailingNode `k 40 0 (symbol \"+\"))"),
        "+",
    ));
    lines.push((
        x,
        "x03_primitives",
        30,
        engine_parser("(andthen (leadingNode `k 12 (symbol \"(\")) (setLhsPrec 3))"),
        "(",
    ));
    // `withFn`: a toolchain function (g02 60, x03 W3) and the identity `fun f => f` (x03 W2,
    // a lambda of the file: the engine's combinator with the same function written in Rust).
    lines.push((
        g,
        "g02_primitives",
        60,
        engine_parser("(withFn atomicFn (andthen (symbol \"(\") (symbol \")\")))"),
        "( ]",
    ));
    let seq = engine_parser("(andthen (symbol \"(\") (symbol \")\"))");
    lines.push((x, "x03_primitives", 42, with_fn_fn(|f| f, seq), "( ]"));
    lines.push((
        x,
        "x03_primitives",
        43,
        engine_parser("(withFn lookaheadFn (symbol \"(\"))"),
        "(",
    ));
    // `ident` with an antiquotation: under `incQuotDepth`, and under `adaptCacheableContext`
    // with the quotation depth 1 and 0 (the depth is not read, rule E31).
    lines.push((
        x,
        "x03_primitives",
        24,
        engine_parser("(incQuotDepth ident)"),
        "$x",
    ));
    for (line, depth) in [(46, 1), (47, 0)] {
        let p = adapt_cacheable_context(
            move |c: &CacheableParserContext| CacheableParserContext {
                quot_depth: depth,
                ..c.clone()
            },
            engine_parser_full("ident"),
        );
        lines.push((x, "x03_primitives", line, p.func, "$x"));
    }
    // The recovery of `declId` (`Command.skipUntil`) in the command category.
    let command = engine_parser("(categoryParser `command 0)");
    for (line, input) in [
        (53, "def 1x : Nat := 1"),
        (54, "def a(b : Nat) := 1"),
        (55, "def foo.{u, 1v, w} : Nat := 1"),
        (56, "def := 1"),
    ] {
        lines.push((g, "g02_primitives", line, command.clone(), input));
    }
    for (line, input) in [
        (33, "def 1x(y : Nat) : Nat := y"),
        (34, "theorem 2t : True := trivial"),
        (35, "def foo.{u, 1v} : Nat := 1"),
        (36, "def foo.{1v w} : Nat := 1"),
        (37, "opaque 1o : Nat"),
        (38, "def 1x{y : Nat} : Nat := y"),
    ] {
        lines.push((x, "x03_primitives", line, command.clone(), input));
    }
    lines
}

/// Phase 3d: every line of [`class_d_lines_of_phase_3d`] prints Lean's state.
#[test]
fn the_class_d_lines_of_phase_3d() {
    let lines = class_d_lines_of_phase_3d();
    assert_eq!(lines.len(), 20, "the class-D lines of phase 3d");
    for (h, id, line, p, input) in &lines {
        check_in_toolchain(*h, id, *line, p, input);
    }
}

/// Whether the state of `p` on `input` in the toolchain environment is the one of the message
/// of `id` at `line` (the comparison of [`check_in_toolchain`] without the assertion).
#[cfg(feature = "instrument-faults")]
fn agrees_in_toolchain(h: Harness, id: &str, line: usize, p: &ParserFn, input: &str) -> bool {
    let module = ParserModuleContext::new(Arc::new(engine::oracle::env().env.clone()));
    let ours = run_in(h, p, input, module);
    message(id, line)
        .split_once(" => ")
        .is_some_and(|(_, state)| state == ours)
}

/// Planted faults of the lines of phase 3d (feature `instrument-faults`): each breaks exactly
/// the lines listed (written before the first run from the stored states), every other line
/// holds. `WithFnDropsResult`: `withFn atomicFn` (g02 60) and `withFn lookaheadFn` (x03 W3,
/// line 43) run their parser unchanged; the identity (x03 W2) and the quotation depth of x03 A1
/// and A2 (not read) hold. `FormatIgnoresWidth`: the 10 states whose stacks Lean breaks at width
/// 120 (g02 53-56, x03 S1-S6).
#[cfg(feature = "instrument-faults")]
#[test]
fn fault_class_d_lines_of_phase_3d() {
    use oxilean_syntax::engine::faults::{with_fault, EngineFault};
    let lines = class_d_lines_of_phase_3d();
    let expected: [(EngineFault, &[(&str, usize)]); 2] = [
        (
            EngineFault::WithFnDropsResult,
            &[("g02_primitives", 60), ("x03_primitives", 43)],
        ),
        (
            EngineFault::FormatIgnoresWidth,
            &[
                ("g02_primitives", 53),
                ("g02_primitives", 54),
                ("g02_primitives", 55),
                ("g02_primitives", 56),
                ("x03_primitives", 33),
                ("x03_primitives", 34),
                ("x03_primitives", 35),
                ("x03_primitives", 36),
                ("x03_primitives", 37),
                ("x03_primitives", 38),
            ],
        ),
    ];
    for (fault, want) in expected {
        let broken: Vec<(&str, usize)> = with_fault(fault, || {
            lines
                .iter()
                .filter(|(h, id, line, p, input)| !agrees_in_toolchain(*h, id, *line, p, input))
                .map(|(_, id, line, _, _)| (*id, *line))
                .collect()
        });
        assert_eq!(broken, want, "{fault:?}: the lines it breaks");
    }
}
