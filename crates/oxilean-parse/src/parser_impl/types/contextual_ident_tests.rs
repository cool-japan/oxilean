//! Regression tests: `abbrev` and `example` are contextual keywords only in
//! declaration position. Used as identifiers in expression, binder or name
//! position they must keep parsing exactly as before.

use super::*;
use crate::lexer::Lexer;

/// Parse one declaration and require that the whole input was consumed.
fn parse_full(src: &str) -> Located<Decl> {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = Parser::new(tokens);
    let decl = match parser.parse_decl() {
        Ok(d) => d,
        Err(e) => panic!("`{src}` must parse, got {e}"),
    };
    assert!(parser.is_eof(), "`{src}` was not consumed to the end");
    decl
}

/// Parse a list of declarations until end of input.
fn parse_all(src: &str) -> Vec<Located<Decl>> {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = Parser::new(tokens);
    let mut out = Vec::new();
    while !parser.is_eof() {
        match parser.parse_decl() {
            Ok(d) => out.push(d),
            Err(e) => panic!("`{src}` must parse, got {e}"),
        }
    }
    out
}

#[test]
fn example_as_both_sides_of_an_equation() {
    let decl = parse_full("theorem t : example = example := sorry");
    match &decl.value {
        Decl::Theorem { name, ty, .. } => {
            assert_eq!(name, "t");
            assert!(matches!(ty.value, SurfaceExpr::App(_, _)));
        }
        other => panic!("expected Theorem, got {other:?}"),
    }
}

#[test]
fn abbrev_as_binder_name() {
    let decl = parse_full("theorem t : forall (abbrev : Nat), abbrev = abbrev := sorry");
    match &decl.value {
        Decl::Theorem { ty, .. } => match &ty.value {
            SurfaceExpr::Pi(binders, _) => assert_eq!(binders[0].name, "abbrev"),
            other => panic!("expected Pi, got {other:?}"),
        },
        other => panic!("expected Theorem, got {other:?}"),
    }
}

#[test]
fn example_as_application_argument_on_the_same_line() {
    let decl = parse_full("theorem t : f example := sorry");
    match &decl.value {
        Decl::Theorem { ty, .. } => match &ty.value {
            SurfaceExpr::App(_, arg) => {
                assert_eq!(arg.value, SurfaceExpr::Var("example".to_string()))
            }
            other => panic!("expected App, got {other:?}"),
        },
        other => panic!("expected Theorem, got {other:?}"),
    }
}

#[test]
fn abbrev_as_application_argument_on_the_same_line() {
    let decl = parse_full("def d : Nat := f abbrev x");
    assert!(matches!(decl.value, Decl::Definition { .. }));
}

#[test]
fn example_and_abbrev_as_declaration_names() {
    let decl = parse_full("def example : Nat := 0");
    assert_eq!(decl.value.name(), Some("example"));
    let decl = parse_full("theorem abbrev : True := trivial");
    assert_eq!(decl.value.name(), Some("abbrev"));
}

#[test]
fn example_as_def_value() {
    let decl = parse_full("def d := example");
    match &decl.value {
        Decl::Definition { val, .. } => {
            assert_eq!(val.value, SurfaceExpr::Var("example".to_string()))
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn identifiers_named_example_in_a_multi_decl_file() {
    let decls = parse_all("def a := 1\ndef b := g example\ndef c := abbrev");
    assert_eq!(decls.len(), 3);
}
