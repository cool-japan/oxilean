//! Tests of the names a case can write (W10 step S0e; included by `tests/native_harness.rs`
//! only): a quote after an identifier character belongs to the name (`atomicFn'`), a component
//! in guillemets is one piece (`Lean.Html.Syntax.«html%»`), and a character literal is read as
//! before.

use super::super::engine::expr::{parse, print, Expr, GUILLEMETS_ARE_PLAIN};
use super::super::harness::cases::parse_cases;
use super::super::harness::expr::{eval_text, privates, resolve_name, NAMES_END_AT_A_QUOTE};
use super::super::harness::lean::case_text;
use oxilean_syntax::grammar::Value;
use oxilean_syntax::name::{Name, NameComponent};

const ATOMIC: &str = "_private.Lean.DocString.Parser.0.Lean.Doc.Parser.atomicFn'";
const HTML: &str = "Lean.Html.Syntax.«html%»";

fn names_of(text: &str) -> Vec<(String, Option<String>)> {
    privates(text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .names
}

fn ident(x: &str) -> Expr {
    Expr::Ident(x.to_owned())
}

/// Expected, written before the first run: a private name keeps its prime, in an ascription
/// and bare; a primed plain constant no longer starts a character literal that swallows what
/// follows; character literals (also of a quote and of a double quote) are read as before; the
/// text for the Lean program is what the case wrote. **Planted fault**
/// ([`NAMES_END_AT_A_QUOTE`]: a quote ends a name, as before S0e): the private name loses its
/// prime and the following private name is not found.
#[test]
fn a_quote_after_an_identifier_character_belongs_to_the_name() {
    let ascribed = format!("({ATOMIC} : ParserFn → ParserFn) (chFn 'a' false)");
    let p = privates(&ascribed).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(p.rust_text, format!("{ATOMIC} (chFn 'a' false)"));
    assert_eq!(p.lean_text, "priv0 (chFn 'a' false)");
    assert_eq!(
        p.names,
        vec![(ATOMIC.to_owned(), Some("ParserFn → ParserFn".to_owned()))]
    );
    let bare = privates("_private.A.0.B.f' _private.A.0.B.g'' 'x' _private.A.0.B.h!")
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(bare.lean_text, "priv0 priv1 'x' priv2");
    assert_eq!(
        bare.names,
        vec![
            ("_private.A.0.B.f'".to_owned(), None),
            ("_private.A.0.B.g''".to_owned(), None),
            ("_private.A.0.B.h!".to_owned(), None),
        ]
    );
    // A primed plain constant before a private name.
    let after = privates("(many1 foo' _private.A.0.b)").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(after.lean_text, "(many1 foo' priv0)");
    assert_eq!(after.rust_text, "(many1 foo' _private.A.0.b)");
    // Character literals are literals: nothing inside them is a name, and a quote after the
    // closing quote of a literal starts the next literal.
    for text in [
        "(chFn 'a' false) (chFn '\\'' true) (chFn '\"' true)",
        "(f 'a''b' '_' \"it's _private.A.0.b\")",
        "(chFn '_private.A.0.b' true)",
    ] {
        let p = privates(text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((p.rust_text.as_str(), p.lean_text.as_str()), (text, text));
        assert!(p.names.is_empty(), "{text}: {:?}", p.names);
    }
    // The expression reader: the primed name is one identifier, the literal a character.
    assert_eq!(
        parse(&p.rust_text),
        Ok(Expr::App(
            Box::new(ident(ATOMIC)),
            vec![Expr::App(
                Box::new(ident("chFn")),
                vec![Expr::Char('a'), Expr::Bool(false)]
            )]
        ))
    );
    // On the Rust side the function had no port until the Verso track declared it (named by its
    // full name, prime included, as "no port"); since the merge of the native family `verso`
    // (2026-12-08) the name resolves to itself, prime included, and the ascribed application
    // is a parser.
    let compiler = crate::engine::oracle::compiler();
    assert_eq!(resolve_name(compiler, ATOMIC), Ok(Some(ATOMIC.to_owned())));
    let applied = eval_text(compiler, &ascribed);
    assert!(matches!(applied, Ok(Value::Parser(_))), "{applied:?}");
    // A primed constant of the grammar data resolves, also under `open Lean Parser`.
    for x in ["Lean.Parser.Term.byTactic'", "Term.byTactic'"] {
        assert_eq!(
            resolve_name(compiler, x),
            Ok(Some("Lean.Parser.Term.byTactic'".to_owned())),
            "{x}"
        );
    }
    // The generated Lean program: the name term has the prime, the call the text as written.
    let cases = parse_cases("t", &format!("c\t\t{ascribed}\t\"ab\"\t0\t-\tfalse\n"))
        .unwrap_or_else(|e| panic!("{e}"));
    let program = case_text(7, &cases[0]).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        program.contains("env.evalConst (ParserFn → ParserFn) {} (Name.mkStr (Name.mkStr"),
        "{program}"
    );
    assert!(
        program.contains("\"Parser\") \"atomicFn'\") with\n"),
        "{program}"
    );
    assert!(
        program.contains("(ToFn.toFn (priv0 (chFn 'a' false)))"),
        "{program}"
    );
    // The planted fault, on this thread: a quote ends a name again.
    NAMES_END_AT_A_QUOTE.with(|f| f.set(true));
    let faulty = privates(&ascribed);
    let faulty_after = privates("(many1 foo' _private.A.0.b)");
    NAMES_END_AT_A_QUOTE.with(|f| f.set(false));
    let lost_its_prime = match &faulty {
        Ok(f) => f.names != p.names,
        Err(_) => true,
    };
    assert!(lost_its_prime, "the planted fault was not seen: {faulty:?}");
    let swallowed = match &faulty_after {
        Ok(f) => f.names.is_empty(),
        Err(_) => true,
    };
    assert!(
        swallowed,
        "the planted fault was not seen: {faulty_after:?}"
    );
}

/// Expected, written before the first run: a component in guillemets is one piece of a name
/// whatever it contains (a colon, a space, a bracket, a quote), in a private name, in an
/// ascription and in a plain constant; the name has the component's text without the
/// guillemets; the printed form is what the case wrote; `Lean.Html.Syntax.«html%»` resolves to
/// its record of the toolchain's grammar data. **Planted fault** (added 09:48, expectation
/// written before its run): with a guillemet read as an ordinary character both readers cut
/// `«a (b»` at its space, and `Lean.Html.Syntax.«html%»` is still one identifier.
#[test]
fn a_component_in_guillemets_is_one_piece() {
    // The reader of private names.
    assert_eq!(
        names_of("_private.A.0.B.«term_::_» x"),
        vec![("_private.A.0.B.«term_::_»".to_owned(), None)]
    );
    assert_eq!(
        names_of("(_private.A.0.B.«a (b» : T → U) 'c'"),
        vec![("_private.A.0.B.«a (b»".to_owned(), Some("T → U".to_owned()))]
    );
    let quoted = privates("X.«it's» _private.A.0.b 'c'").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(quoted.lean_text, "X.«it's» priv0 'c'");
    let html = privates(HTML).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        (html.rust_text.as_str(), html.lean_text.as_str()),
        (HTML, HTML)
    );
    assert!(html.names.is_empty());
    // The expression reader.
    assert_eq!(parse(HTML), Ok(ident(HTML)));
    assert_eq!(
        parse("f «a (b» 'c' X.«y: z».w"),
        Ok(Expr::App(
            Box::new(ident("f")),
            vec![ident("«a (b»"), Expr::Char('c'), ident("X.«y: z».w")]
        ))
    );
    for text in [HTML, "f «a (b» 'c' X.«y: z».w", "(many Command.«open»)"] {
        let e = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(parse(&print(&e)), Ok(e), "{text}");
    }
    assert_eq!(print(&ident(HTML)), HTML);
    // The name: four components, the last one `html%`.
    let name = Name::from_display(HTML).unwrap_or_else(|e| panic!("{e:?}"));
    let components: Vec<String> = name
        .components()
        .into_iter()
        .map(|c| match c {
            NameComponent::Str(s) => s.to_string(),
            NameComponent::Num(n) => n.to_string(),
        })
        .collect();
    assert_eq!(components, ["Lean", "Html", "Syntax", "html%"]);
    assert_eq!(name.to_string(), HTML);
    // The record of the toolchain's grammar data, by that name; and under `open Lean`.
    let compiler = crate::engine::oracle::compiler();
    assert_eq!(resolve_name(compiler, HTML), Ok(Some(HTML.to_owned())));
    assert_eq!(
        resolve_name(compiler, "Html.Syntax.«html%»"),
        Ok(Some(HTML.to_owned()))
    );
    let value = eval_text(compiler, HTML);
    assert!(value.is_ok_and(|v| v.into_parser().is_ok()), "{HTML}");
    // The planted fault ([`GUILLEMETS_ARE_PLAIN`]: a guillemet is an ordinary character): a
    // component that holds a space is cut there, in both readers. The name of the html term
    // holds no such character: it reads as one identifier with the fault too (which is why
    // the authors' html cases were read before S0e).
    let whole_expr = parse("f «a (b» 'c' X.«y: z».w");
    let whole_names = privates("(_private.A.0.B.«a (b» : T → U) 'c'").map(|p| p.names);
    GUILLEMETS_ARE_PLAIN.with(|f| f.set(true));
    let cut_expr = parse("f «a (b» 'c' X.«y: z».w");
    let cut_names = privates("(_private.A.0.B.«a (b» : T → U) 'c'").map(|p| p.names);
    let html_with_fault = parse(HTML);
    GUILLEMETS_ARE_PLAIN.with(|f| f.set(false));
    assert!(whole_expr.is_ok() && whole_names.is_ok());
    assert_ne!(cut_expr, whole_expr, "the planted fault was not seen");
    assert_ne!(cut_names, whole_names, "the planted fault was not seen");
    assert_eq!(html_with_fault, Ok(ident(HTML)));
    // The generated Lean program has the name as the case wrote it.
    let cases = parse_cases("t", &format!("c\t\t{HTML}\t\"html%{{}}\"\t0\t-\tfalse\n"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        case_text(0, &cases[0]),
        Ok(format!(
            "#eval runNative \"c\" (ToFn.toFn ({HTML})) \"html%{{}}\" 0 none false ({{}} : \
             Options) ([] : List Name)\n"
        ))
    );
}
