//! `CommandParser` on the `abbrev` / `example` / `opaque` / `instance` forms.

use crate::ast_impl::{AttributeKind, Decl};
use crate::command::*;
use crate::lexer::Lexer;

/// Lex `src` and parse it as one command.
fn command(src: &str) -> Command {
    let tokens = Lexer::new(src).tokenize();
    let mut parser = CommandParser::new();
    match parser.parse_command(&tokens) {
        Ok(c) => c,
        Err(e) => panic!("`{src}` must parse, got {e}"),
    }
}

#[test]
fn abbrev_example_and_opaque_are_delegated_to_the_declaration_parser() {
    match command("abbrev N := Nat") {
        Command::Decl(Decl::Definition { name, attrs, .. }) => {
            assert_eq!(name, "N");
            assert_eq!(attrs, vec![AttributeKind::Reducible]);
        }
        other => panic!("expected a Definition, got {other:?}"),
    }
    match command("example : Nat := 0") {
        Command::Decl(d) => assert!(d.is_example()),
        other => panic!("expected a Decl, got {other:?}"),
    }
    match command("opaque f : Nat -> Nat") {
        Command::Decl(d) => assert!(d.is_opaque()),
        other => panic!("expected a Decl, got {other:?}"),
    }
}

#[test]
fn contextual_keywords_are_command_keywords() {
    use crate::tokens::TokenKind;
    assert!(CommandParser::is_command_keyword(&TokenKind::Ident(
        "abbrev".to_string()
    )));
    assert!(CommandParser::is_command_keyword(&TokenKind::Ident(
        "example".to_string()
    )));
}

#[test]
fn anonymous_instance_with_priority_clause() {
    match command("instance (priority := 100) : Inhabited Nat := sorry") {
        Command::Instance { name, priority, .. } => {
            assert_eq!(name, "_");
            assert_eq!(priority, Some(100));
        }
        other => panic!("expected Instance, got {other:?}"),
    }
    match command("instance (priority := low) foo : Bar a := sorry") {
        Command::Instance { name, priority, .. } => {
            assert_eq!(name, "foo");
            assert_eq!(priority, None);
        }
        other => panic!("expected Instance, got {other:?}"),
    }
    match command("instance : Foo := sorry") {
        Command::Instance { name, .. } => assert_eq!(name, "_"),
        other => panic!("expected Instance, got {other:?}"),
    }
}
