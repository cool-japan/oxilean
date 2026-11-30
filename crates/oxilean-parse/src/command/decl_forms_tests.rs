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

#[test]
fn alias_is_delegated_to_the_declaration_parser() {
    use crate::ast_impl::AliasNames;
    match command("alias foo := Nat.add_comm") {
        Command::Decl(Decl::Alias { names, target }) => {
            assert_eq!(names, AliasNames::Single("foo".to_string()));
            assert_eq!(target, "Nat.add_comm");
        }
        other => panic!("expected an Alias, got {other:?}"),
    }
    match command("alias ⟨of_le, _⟩ := le_iff") {
        Command::Decl(Decl::Alias { names, .. }) => assert_eq!(
            names,
            AliasNames::Iff {
                mp: Some("of_le".to_string()),
                mpr: None
            }
        ),
        other => panic!("expected an Alias, got {other:?}"),
    }
}

#[test]
fn alias_is_not_a_command_keyword_so_it_stays_a_binder_name() {
    use crate::tokens::TokenKind;
    assert!(!CommandParser::is_command_keyword(&TokenKind::Ident(
        "alias".to_string()
    )));
}

#[test]
fn class_inductive_and_class_abbrev_are_delegated_to_the_declaration_parser() {
    match command("class inductive C : Prop | a : C") {
        Command::Decl(Decl::Inductive { name, is_class, .. }) => {
            assert_eq!(name, "C");
            assert!(is_class);
        }
        other => panic!("expected a class inductive, got {other:?}"),
    }
    match command("class abbrev Both (α : Type) := Foo α, Bar α") {
        Command::Decl(Decl::ClassAbbrev { name, parents, .. }) => {
            assert_eq!(name, "Both");
            assert_eq!(parents.len(), 2);
        }
        other => panic!("expected a class abbrev, got {other:?}"),
    }
    // A plain class still goes through the command parser's own rule.
    assert!(matches!(
        command("class Foo (α : Type) where"),
        Command::Class { .. }
    ));
}

#[test]
fn variable_reads_anonymous_instance_and_strict_binders() {
    use crate::ast_impl::BinderKind;
    match command("variable {\u{3b1} : Type} [Monoid \u{3b1}] [inst : Group \u{3b1}] \u{2983}x : \u{3b1}\u{2984}") {
        Command::Variable { binders, .. } => {
            let shape: Vec<(String, BinderKind, bool)> = binders
                .iter()
                .map(|b| (b.name.clone(), b.info.clone(), b.ty.is_some()))
                .collect();
            assert_eq!(
                shape,
                [
                    ("\u{3b1}".to_string(), BinderKind::Implicit, true),
                    ("_".to_string(), BinderKind::Instance, true),
                    ("inst".to_string(), BinderKind::Instance, true),
                    ("x".to_string(), BinderKind::StrictImplicit, true),
                ]
            );
        }
        other => panic!("expected Variable, got {other:?}"),
    }
}

/// D10: a Lean-form notation command read by the command parser registers
/// its notation, and a later declaration is parsed with it.
#[test]
fn lean_notation_command_registers_in_the_environment() {
    use crate::Lexer;
    let mut parser = CommandParser::new();
    let tokens = Lexer::new("infixl:65 \" +++ \" => f").tokenize();
    match parser.parse_command(&tokens) {
        Ok(Command::Notation {
            kind,
            name,
            prec,
            body,
            ..
        }) => {
            assert_eq!(kind, NotationKind::Infix);
            assert_eq!(name, "+++");
            assert_eq!(prec, Some(65));
            assert_eq!(body, "f");
        }
        other => panic!("expected a notation command, got {other:?}"),
    }
    let tokens = Lexer::with_env("def x := a +++ b", parser.env()).tokenize();
    match parser.parse_command(&tokens) {
        Ok(Command::Decl(crate::Decl::Definition { val, .. })) => {
            assert!(format!("{:?}", val.value).contains("Apply(\"f\")"));
        }
        other => panic!("expected a definition, got {other:?}"),
    }
}

/// D10: the older OxiLean form with a symbol is registered as the Lean
/// command it stands for.
#[test]
fn legacy_symbol_notation_registers_in_the_environment() {
    use crate::Lexer;
    let mut parser = CommandParser::new();
    let tokens = Lexer::new("infixl 65 \"⊕⊕\" := g").tokenize();
    assert!(matches!(
        parser.parse_command(&tokens),
        Ok(Command::Notation { .. })
    ));
    assert!(parser.env().is_token("⊕⊕"));
}

/// D10: a command the reader rejects is an error, not a silent success.
#[test]
fn rejected_lean_notation_command_is_an_error() {
    let mut parser = CommandParser::new();
    let tokens = crate::Lexer::new("scoped infixl:65 \" +++ \" => f").tokenize();
    assert!(parser.parse_command(&tokens).is_err());
}
