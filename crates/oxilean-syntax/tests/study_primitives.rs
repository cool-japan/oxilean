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
//! Waiting, case by case (the phase of the plan that brings the function):
//!
//! * phase 3, the engine's combinators: `<|>` (g02 30, x03 I6), `>>` (x03 I10, g02 49), `ident`
//!   with antiquotations (x03 I9, A1, A2), `setLhsPrec` and `leadingNode` / `trailingNode`
//!   (g02 44-47, x03 L1-L3), `withFn atomicFn` / `lookaheadFn` (g02 60-61, x03 W2-W3),
//!   `checkPrec` (g02 64-65, x03 A3-A4), `checkColGt` / `checkColGe` with a saved position
//!   (g02 67-68, x03 A5-A6), `runParserCategory` through a `syntax` rule (g02 36);
//! * phase 3 with the command grammar: the recovery of `declId` through `Command.skipUntil`
//!   (`categoryParser command`, g02 53-56, x03 S1-S6);
//! * phase 4, the command side: the generated kind names of `syntax`/`macro_rules` (x03 C7).

mod common;
#[path = "study/mod.rs"]
mod study;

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

fn show_stx(stx: &Syntax) -> String {
    match stx {
        Syntax::Missing => "<missing>".to_owned(),
        Syntax::Ident(i) => format!("`{}", i.val),
        Syntax::Atom(a) => format!("{:?}", a.val.to_string()),
        Syntax::Node(_) => panic!("no node is expected from these cases: {stx:?}"),
    }
}

/// Runs `p` on `input` as the harnesses do and prints the state in their format.
fn run(h: Harness, p: &ParserFn, input: &str) -> String {
    let mut s = ParserState::new(input, BytePos::ZERO);
    let file = match h {
        Harness::G02 => "<input>",
        Harness::X03 => "<v>",
    };
    run_parser_fn(
        p,
        InputContext::new(input, file),
        ParserModuleContext::new(Arc::new(EmptyEnv)),
        table(),
        &mut s,
    );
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
    let want = message(id, line);
    let (head, state) = want.split_once(" => ").expect("a `=>` in the message");
    assert!(
        head.ends_with(&format!("«{input}»")),
        "{id}:{line}: input {head:?}"
    );
    assert_eq!(run(h, p, input), state, "{id}:{line} «{input}»");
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
