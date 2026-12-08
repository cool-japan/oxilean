//! Tests of notation commands inside a file (D10).

use super::Parser;
use crate::ast_impl::{AstNotationKind, Decl, SurfaceExpr};

/// Parse every declaration of `src` with [`Parser::from_source`].
fn parse_all(src: &str) -> Vec<Decl> {
    let mut parser = Parser::from_source(src);
    let mut out = Vec::new();
    while !parser.is_eof() {
        match parser.parse_decl() {
            Ok(d) => out.push(d.value),
            Err(e) => panic!("{e}\n  in: {src}"),
        }
    }
    out
}

/// The value of the definition `name` among `decls` (searching namespaces
/// and sections).
fn def_value(decls: &[Decl], name: &str) -> Option<SurfaceExpr> {
    for d in decls {
        match d {
            Decl::Definition { name: n, val, .. } if n == name => return Some(val.value.clone()),
            Decl::Namespace { decls, .. } | Decl::SectionDecl { decls, .. } => {
                let inner: Vec<Decl> = decls.iter().map(|d| d.value.clone()).collect();
                if let Some(v) = def_value(&inner, name) {
                    return Some(v);
                }
            }
            _ => {}
        }
    }
    None
}

#[test]
fn a_notation_command_takes_effect_for_the_rest_of_the_file() {
    let src = "infixl:65 \" +++ \" => f\ndef x := a +++ b +++ c\n";
    let decls = parse_all(src);
    match &decls[0] {
        Decl::NotationDecl {
            kind,
            prec,
            notation,
            ..
        } => {
            assert_eq!(*kind, AstNotationKind::Infixl);
            assert_eq!(*prec, Some(65));
            assert_eq!(notation, "infixl:65 \" +++ \" => f");
        }
        other => panic!("expected a notation declaration, got {other:?}"),
    }
    let Some(val) = def_value(&decls, "x") else {
        panic!("no definition x");
    };
    // `(a +++ b) +++ c`, both through the notation `f`.
    let shown = format!("{val:?}");
    assert_eq!(shown.matches("Apply(\"f\")").count(), 2, "{shown}");
}

#[test]
fn a_new_token_is_lexed_after_its_command() {
    // Before the command `ℝ≥0` is `ℝ` `≥` `0`; after it, one token.
    let src = "def y := ℝ≥0\nnotation \"ℝ≥0\" => NNReal\ndef z := ℝ≥0\n";
    let decls = parse_all(src);
    let Some(y) = def_value(&decls, "y") else {
        panic!("no y");
    };
    let Some(z) = def_value(&decls, "z") else {
        panic!("no z");
    };
    assert!(!format!("{y:?}").contains("NNReal"), "{y:?}");
    assert!(format!("{z:?}").contains("NNReal"), "{z:?}");
}

#[test]
fn a_postfix_token_splits_an_identifier_only_after_it_is_declared() {
    let src = "postfix:max \"ᵀ\" => transpose\ndef t := Aᵀ.det\n";
    let decls = parse_all(src);
    let Some(t) = def_value(&decls, "t") else {
        panic!("no t");
    };
    let shown = format!("{t:?}");
    assert!(
        shown.contains("transpose") && shown.contains("det"),
        "{shown}"
    );
}

#[test]
fn local_notation_ends_with_its_section() {
    let src = "section\nlocal notation \"σσ\" => 1\ndef a := σσ\nend\ndef b := σσ\n";
    let decls = parse_all(src);
    let Some(a) = def_value(&decls, "a") else {
        panic!("no a");
    };
    let Some(b) = def_value(&decls, "b") else {
        panic!("no b");
    };
    assert!(format!("{a:?}").contains("Notation"), "{a:?}");
    assert_eq!(b, SurfaceExpr::Var("σσ".to_string()));
}

#[test]
fn scoped_notation_is_active_in_its_namespace_and_after_open() {
    let src = "namespace N.M\nscoped infixl:65 \" ⊞ \" => g\ndef a := x ⊞ y\nend N.M\n\
               open N.M\ndef b := x ⊞ y\n";
    let decls = parse_all(src);
    for name in ["a", "b"] {
        let Some(v) = def_value(&decls, name) else {
            panic!("no {name}");
        };
        assert!(format!("{v:?}").contains("Apply(\"g\")"), "{name}: {v:?}");
    }
}

#[test]
fn scoped_notation_is_inactive_outside_its_namespace() {
    let src = "namespace N\nscoped infixl:65 \" ⊞ \" => g\nend N\ndef b := x ⊞ y\n";
    let mut parser = Parser::from_source(src);
    assert!(parser.parse_decl().is_ok());
    // `⊞` is no token here: the definition stops before it.
    let stopped = match parser.parse_decl() {
        Ok(d) => {
            assert_eq!(format!("{:?}", d.value).matches("Apply(\"g\")").count(), 0);
            !parser.is_eof()
        }
        Err(_) => true,
    };
    assert!(stopped);
}

#[test]
fn a_notation_command_ends_an_application_on_the_previous_line() {
    let src = "def a := f x\nnotation \"⊥⊥\" => 0\ndef b := ⊥⊥\n";
    let decls = parse_all(src);
    assert_eq!(decls.len(), 3);
    let Some(b) = def_value(&decls, "b") else {
        panic!("no b");
    };
    assert!(format!("{b:?}").contains("Notation"), "{b:?}");
}

#[test]
fn a_parser_without_the_source_reports_the_command() {
    let tokens = crate::Lexer::new("notation \"⊥⊥\" => 0").tokenize();
    let mut parser = Parser::new(tokens);
    let Err(e) = parser.parse_decl() else {
        panic!("expected an error");
    };
    assert!(e.to_string().contains("from_source"), "{e}");
}

#[test]
fn a_rejected_command_is_an_error() {
    let mut parser = Parser::from_source("scoped notation \"⊥⊥\" => 0");
    assert!(parser.parse_decl().is_err());
}

#[test]
fn an_identifier_named_like_a_command_word_is_still_an_identifier() {
    let decls = parse_all("def prefix := 1\ndef q := prefix\n");
    assert_eq!(decls.len(), 2);
}

#[test]
fn an_expansion_may_use_a_notation_declared_before_it() {
    // `⊕⊕`'s right-hand side uses `+++`, a notation of the file: it is read
    // in the environment the command is declared in.
    let src = "infixl:65 \" +++ \" => f\nnotation \"⊕⊕\" => a +++ b\ndef x := ⊕⊕\n";
    let mut parser = Parser::from_source(src);
    let mut last = None;
    while !parser.is_eof() {
        match parser.parse_decl() {
            Ok(d) => last = Some(d.value),
            Err(e) => panic!("{e}"),
        }
    }
    let Some(Decl::Definition { val, .. }) = last else {
        panic!("expected the definition last");
    };
    let SurfaceExpr::Notation(app) = &val.value else {
        panic!("expected a notation, got {:?}", val.value);
    };
    let expanded = match crate::notation_system::expand_notation(&app.def, &app.args) {
        Ok(e) => e,
        Err(e) => panic!("{e}"),
    };
    assert!(
        format!("{:?}", expanded.value).contains("Apply(\"f\")"),
        "{:?}",
        expanded.value
    );
}
