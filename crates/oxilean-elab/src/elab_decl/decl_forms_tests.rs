//! Elaboration of the `abbrev`, `opaque`, `example` and `instance ... :=`
//! declaration forms produced by the parser.

use super::*;
use oxilean_kernel::{Environment, Expr, Level, Name};
use oxilean_parse::{AttributeKind, Decl, Lexer, Parser};

/// Parse one declaration from `src`.
fn parse(src: &str) -> Decl {
    let mut parser = Parser::new(Lexer::new(src).tokenize());
    match parser.parse_decl() {
        Ok(d) => d.value,
        Err(e) => panic!("`{src}` must parse, got {e}"),
    }
}

/// Elaborate one declaration from `src` in an empty environment.
fn elab(src: &str) -> PendingDecl {
    let env = Environment::new();
    match elaborate_decl(&env, &parse(src)) {
        Ok(p) => p,
        Err(e) => panic!("`{src}` must elaborate, got {e}"),
    }
}

#[test]
fn instance_with_value_checks_the_value_against_the_full_type() {
    match elab("instance instT : Type := Prop") {
        PendingDecl::Definition {
            name,
            ty,
            val,
            attrs,
        } => {
            assert_eq!(name, Name::str("instT"));
            assert_eq!(ty, Expr::Sort(Level::succ(Level::zero())));
            assert_eq!(val, Expr::Sort(Level::zero()));
            assert_eq!(attrs, vec![AttributeKind::Instance]);
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn opaque_with_value_elaborates_to_an_opaque_constant() {
    match elab("opaque o : Type := Prop") {
        PendingDecl::Opaque { name, ty, val } => {
            assert_eq!(name, Name::str("o"));
            assert_eq!(ty, Expr::Sort(Level::succ(Level::zero())));
            assert_eq!(val, Expr::Sort(Level::zero()));
        }
        other => panic!("expected Opaque, got {other:?}"),
    }
}

#[test]
fn opaque_without_value_elaborates_to_an_axiom() {
    assert!(matches!(elab("opaque o : Type"), PendingDecl::Axiom { .. }));
}

#[test]
fn abbrev_elaborates_to_a_reducible_definition() {
    match elab("abbrev T : Type := Prop") {
        PendingDecl::Definition { name, attrs, .. } => {
            assert_eq!(name, Name::str("T"));
            assert_eq!(attrs, vec![AttributeKind::Reducible]);
            assert!(process_attributes(&attrs).is_reducible);
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn example_elaborates_under_its_synthetic_name() {
    match elab("example : Type := Prop") {
        PendingDecl::Definition { name, .. } => assert_eq!(name, Name::str("_example_1")),
        other => panic!("expected Definition, got {other:?}"),
    }
}
