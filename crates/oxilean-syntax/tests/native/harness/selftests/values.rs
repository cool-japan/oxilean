//! Tests of the structure values of the case language (S0c1b entry 4; included by
//! `tests/native_harness.rs` only): reader and writer round trip for every form, the values the
//! harness's evaluator makes of them, a constant without a port, and the planted fault of the
//! reader (a field dropped).

use super::super::engine::expr::{parse, print, Expr, READER_DROPS_A_FIELD};
use super::super::harness::expr::{eval_text, EvalError};
use oxilean_syntax::grammar::Value;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::Parser;

/// Canonical texts of every form (the writer's spelling), each read and written back unchanged.
pub const FORMS: &[&str] = &[
    "f {}",
    "f { a := 1, b := \"x\", c := true }",
    "f { a := { b := {} } }",
    "f none",
    "f (some 3)",
    "f (some (some none))",
    "f { m := some 2, n := none }",
    "f [1, 2]",
    "f #[{}, { a := 1 }]",
    "f [.a, .b 1]",
    "f ⟨1, 0⟩",
    "f ⟨⟨1, 2⟩, ⟨3⟩⟩",
    "f ⟨5⟩",
    "f .numDot",
    "f (.ordered .numDot)",
    "f (.c (g 1) { a := 2 })",
    "f ({} : Lean.Doc.Parser.BlockCtxt)",
    "f (g 1 : Nat → Parser)",
    "f { tail := Lean.Doc.Parser.skipFn, p := many ident }",
    "f [\"a\", \"b\"] [] `a.b 'c' '\\n' \"q\\\"\\\\\"",
];

fn read(text: &str) -> Expr {
    parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// Expected (before the first run): `print(parse(t)) == t` and `parse(print(e)) == e` for every
/// form; the reader's shapes of a few forms as written in the test.
#[test]
fn every_form_reads_and_writes_back() {
    for text in FORMS {
        let e = read(text);
        assert_eq!(&print(&e), text, "{e:?}");
        assert_eq!(read(&print(&e)), e, "{text}");
    }
    assert_eq!(
        read("f { a := 1 , b := g x }"),
        Expr::App(
            Box::new(Expr::Ident("f".to_owned())),
            vec![Expr::Struct(vec![
                ("a".to_owned(), Expr::Nat(1)),
                (
                    "b".to_owned(),
                    Expr::App(
                        Box::new(Expr::Ident("g".to_owned())),
                        vec![Expr::Ident("x".to_owned())]
                    )
                ),
            ])]
        )
    );
    assert_eq!(read("⟨5⟩"), Expr::Pos(5));
    assert_eq!(read("⟨1, 0⟩"), Expr::Anon(vec![Expr::Nat(1), Expr::Nat(0)]));
    assert_eq!(read("[]"), Expr::Strs(Vec::new()));
    assert_eq!(
        read("(.ordered .numDot)"),
        Expr::Ctor(
            "ordered".to_owned(),
            vec![Expr::Ctor("numDot".to_owned(), Vec::new())]
        )
    );
    assert_eq!(
        read("some x"),
        Expr::Opt(Some(Box::new(Expr::Ident("x".to_owned()))))
    );
    assert_eq!(
        read("(x : A (B C))"),
        Expr::Ascribed(Box::new(Expr::Ident("x".to_owned())), "A (B C)".to_owned())
    );
    // What the reader rejects.
    for bad in [
        "f { a 1 }",
        "f { a := 1",
        "f [1,, 2]",
        "f (x : )",
        "f { := 1 }",
        "f .",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

/// Planted fault of the reader (expected before the first run): with
/// [`READER_DROPS_A_FIELD`] on, the round trip of every form with a non-empty structure
/// instance fails; off again, it holds.
#[test]
fn planted_dropped_field_is_caught_by_the_round_trip() {
    let with_fields: Vec<&str> = FORMS.iter().copied().filter(|t| t.contains(":=")).collect();
    assert_eq!(with_fields.len(), 6);
    READER_DROPS_A_FIELD.with(|f| f.set(true));
    let caught: Vec<&str> = with_fields
        .iter()
        .copied()
        .filter(|t| parse(t).map(|e| print(&e)).as_deref() != Ok(*t))
        .collect();
    READER_DROPS_A_FIELD.with(|f| f.set(false));
    assert_eq!(caught, with_fields);
    for text in &with_fields {
        assert_eq!(&print(&read(text)), text);
    }
}

fn value(text: &str) -> Result<Value<Parser>, EvalError> {
    eval_text(super::super::engine::oracle::compiler(), text)
}

/// The harness's evaluator turns every form into the grammar's value forms (expected before
/// the first run): fields by name in the written order, absent fields absent, `⟨n⟩` the number,
/// `⟨a, b⟩` the anonymous constructor, the ascription's value its expression's.
#[test]
fn forms_evaluate_to_the_value_forms() {
    let v =
        value("{ b := 1, a := some (many ident), c := none }").unwrap_or_else(|e| panic!("{e}"));
    let fields = v.as_struct().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        fields.iter().map(|(f, _)| &**f).collect::<Vec<_>>(),
        vec!["b", "a", "c"]
    );
    assert!(matches!(v.field("d"), Ok(None)));
    let a = v
        .field("a")
        .ok()
        .flatten()
        .and_then(|a| a.as_opt().ok())
        .flatten();
    assert!(
        a.is_some_and(|p| p.as_parser().is_ok()),
        "some (many ident) holds a parser"
    );
    let c = v
        .field("c")
        .ok()
        .flatten()
        .map(|c| c.as_opt().map(|o| o.is_none()));
    assert_eq!(c, Some(Ok(true)));
    let v = value("(.ordered .numDot)").unwrap_or_else(|e| panic!("{e}"));
    let (ctor, args) = v.as_ctor().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(ctor, &Name::dotted("ordered"));
    assert!(args[0]
        .as_ctor()
        .is_ok_and(|(c, a)| *c == Name::dotted("numDot") && a.is_empty()));
    let v = value("⟨1, 0⟩").unwrap_or_else(|e| panic!("{e}"));
    assert!(v
        .as_ctor()
        .is_ok_and(|(c, a)| c.is_anonymous() && a.len() == 2));
    assert!(value("⟨7⟩").is_ok_and(|v| v.as_nat() == Ok(7)));
    let v = value("[{}, { a := 1 }]").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(v.as_list().map(<[_]>::len), Ok(2));
    let v = value("({ a := 1 } : T)").unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(v.field("a"), Ok(Some(Value::Nat(1)))));
}

/// A constant without a port names itself (expected before the first run): the head of an
/// application, a bare constant inside a structure instance, an argument of a known parser
/// function; an error of another kind inside the arguments is still reported. The constants were
/// Verso's `documentFn`, `textFn` and `skipFn` until the merge of the native family `verso`
/// (2026-12-08) declared them; since then two functions of `Lean/DocString/Parser.lean` that the
/// family does not declare: `ifVersoFn` (:2250) and `ifVersoModuleDocsFn` (:2275).
#[test]
fn a_constant_without_a_port_is_named() {
    let no_port = |text: &str| match value(text) {
        Err(EvalError::NoPort(x)) => x,
        other => panic!("{text}: {other:?}"),
    };
    assert_eq!(
        no_port("Lean.Doc.Parser.ifVersoFn {}"),
        "Lean.Doc.Parser.ifVersoFn"
    );
    assert_eq!(
        no_port("Lean.Doc.Parser.ifVersoModuleDocsFn { tail := Lean.Doc.Parser.ifVersoFn }"),
        "Lean.Doc.Parser.ifVersoModuleDocsFn"
    );
    assert_eq!(
        no_port("{ tail := Lean.Doc.Parser.ifVersoFn }"),
        "Lean.Doc.Parser.ifVersoFn"
    );
    assert_eq!(
        no_port("(many (Lean.Doc.Parser.ifVersoFn {}))"),
        "Lean.Doc.Parser.ifVersoFn"
    );
    assert!(matches!(
        value("Lean.Doc.Parser.ifVersoFn (rawFn 1)"),
        Err(EvalError::Other(_))
    ));
}

/// The second spelling of `forbid=` (S0c1b entry 5; expected before the first run): a token
/// with `;`, a tab, a line end or a leading `"` is written as a JSON string literal and read
/// back; every other token keeps the plain spelling byte for byte (the comment family's hashed
/// files use it); a malformed JSON value is an error.
#[test]
fn forbid_carries_every_token() {
    use super::super::harness::cases::{ctx_text, forbid_text, parse_ctx};
    for (tk, text) in [
        (":=", "forbid=:="),
        ("a\"b", "forbid=a\"b"),
        (";", "forbid=\";\""),
        ("a;b", "forbid=\"a;b\""),
        ("\"", "forbid=\"\\\"\""),
        ("\"x", "forbid=\"\\\"x\""),
        ("a\tb", "forbid=\"a\\tb\""),
        ("é;\n", "forbid=\"é;\\n\""),
    ] {
        assert_eq!(forbid_text(tk), text, "{tk:?}");
        let full = format!("prec=1;{text};saved=2");
        let ctx = parse_ctx(&full).unwrap_or_else(|e| panic!("{full}: {e}"));
        assert_eq!(ctx.forbid.as_deref(), Some(tk));
        assert_eq!((ctx.prec, ctx.saved), (Some(1), Some(2)));
        assert_eq!(ctx_text(&ctx), full);
        let last = parse_ctx(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(last.forbid.as_deref(), Some(tk));
    }
    for bad in [
        "forbid=\"a",
        "forbid=\"a\"b",
        "forbid=\"\"",
        "forbid=\"\\q\"",
        "forbid=",
    ] {
        assert!(parse_ctx(bad).is_err(), "{bad}");
    }
}
