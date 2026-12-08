//! Regression tests of the W6a review findings: identifiers that begin with
//! a declared token, binders, the end of an application, the extent of a
//! notation command, hygiene of expansions, and the scope commands
//! (`namespace`, `section`, `end`, `open`).

use super::Parser;
use crate::ast_impl::{Decl, Literal, Located, SurfaceExpr};

/// Parse every declaration of `src`; an error skips one token, as the
/// drivers do. Returns the declarations and the error messages.
fn parse_file(src: &str) -> (Vec<Decl>, Vec<String>) {
    let mut parser = Parser::from_source(src);
    let mut decls = Vec::new();
    let mut errors = Vec::new();
    while !parser.is_eof() {
        match parser.parse_decl() {
            Ok(d) => decls.push(d.value),
            Err(e) => {
                errors.push(e.to_string());
                parser.advance();
            }
        }
    }
    (decls, errors)
}

/// The value of the last definition named `name`, searching blocks.
fn value_of(decls: &[Decl], name: &str) -> Option<SurfaceExpr> {
    let mut found = None;
    for d in decls {
        match d {
            Decl::Definition { name: n, val, .. } if n == name => found = Some(val.value.clone()),
            Decl::Namespace { decls, .. } | Decl::SectionDecl { decls, .. } => {
                let inner: Vec<Decl> = decls.iter().map(|d| d.value.clone()).collect();
                if let Some(v) = value_of(&inner, name) {
                    found = Some(v);
                }
            }
            _ => {}
        }
    }
    found
}

/// The value of `def t := <term>` after the preamble `pre`, or the errors.
fn term_after(pre: &str, term: &str) -> Result<SurfaceExpr, Vec<String>> {
    term_in(pre, term, "")
}

/// [`term_after`] with `post` after the definition (the `end`s of blocks
/// the preamble opened).
fn term_in(pre: &str, term: &str, post: &str) -> Result<SurfaceExpr, Vec<String>> {
    let src = format!("{pre}\ndef t := {term}\n{post}\n");
    let (decls, errors) = parse_file(&src);
    if !errors.is_empty() {
        return Err(errors);
    }
    value_of(&decls, "t").ok_or_else(|| vec!["no definition `t`".to_string()])
}

fn is_notation(e: &SurfaceExpr, text: &str) -> bool {
    matches!(e, SurfaceExpr::Notation(app) if format!("{:?}", app.def.items).contains(text))
}

/// A projection chain of names (`a.b.c`) or a name.
fn dotted(e: &SurfaceExpr) -> Option<String> {
    match e {
        SurfaceExpr::Var(n) => Some(n.clone()),
        SurfaceExpr::Proj(inner, f) => dotted(&inner.value).map(|b| format!("{b}.{f}")),
        _ => None,
    }
}

fn app_parts(e: &SurfaceExpr) -> (SurfaceExpr, Vec<SurfaceExpr>) {
    let mut args = Vec::new();
    let mut head = e.clone();
    while let SurfaceExpr::App(f, a) = head.clone() {
        args.push(a.value.clone());
        head = f.value.clone();
    }
    args.reverse();
    (head, args)
}

const PI: &str = "notation \"\u{3c0}\" => pi'";

// --- Identifiers that begin with a declared token (review blocker) ---------

#[test]
fn an_identifier_that_begins_with_a_token_is_an_identifier() {
    // Lean: `π.x` is the identifier `π.x` (the identifier is longer than the
    // token `π`), `π` alone and `π.1` use the notation.
    let e = term_after(PI, "\u{3c0}.x").expect("parses");
    assert_eq!(dotted(&e).as_deref(), Some("\u{3c0}.x"), "{e:?}");
    let e = term_after(PI, "\u{3c0}.x.y").expect("parses");
    assert_eq!(dotted(&e).as_deref(), Some("\u{3c0}.x.y"), "{e:?}");
    let e = term_after(PI, "\u{3c0}").expect("parses");
    assert!(is_notation(&e, "\u{3c0}"), "{e:?}");
    let e = term_after(PI, "\u{3c0}.1").expect("parses");
    match &e {
        SurfaceExpr::Proj(inner, f) => {
            assert_eq!(f, "1");
            assert!(is_notation(&inner.value, "\u{3c0}"), "{e:?}");
        }
        other => panic!("expected a projection of the notation, got {other:?}"),
    }
    // `f π.x` applies `f` to the identifier; `f π.1 y` to the projection and `y`.
    let e = term_after(PI, "f \u{3c0}.x").expect("parses");
    let (head, args) = app_parts(&e);
    assert_eq!(dotted(&head).as_deref(), Some("f"));
    assert_eq!(args.len(), 1);
    assert_eq!(dotted(&args[0]).as_deref(), Some("\u{3c0}.x"));
    let e = term_after(PI, "f \u{3c0}.1 y").expect("parses");
    let (_, args) = app_parts(&e);
    assert_eq!(args.len(), 2, "{e:?}");
}

#[test]
fn a_declared_token_is_not_a_binder_name() {
    // Lean: `def t3 (π : Nat)` and `∀ π, π` are errors once `π` is a token.
    let (_, errors) = parse_file(&format!("{PI}\ndef t3 (\u{3c0} : Nat) : Nat := 1\n"));
    assert!(
        !errors.is_empty(),
        "a token as a binder name must be an error"
    );
    assert!(term_after(PI, "\u{2200} \u{3c0}, \u{3c0}").is_err());
    // Without the notation it is an ordinary name.
    let (_, errors) = parse_file("def t3 (\u{3c0} : Nat) : Nat := 1\n");
    assert!(errors.is_empty(), "{errors:?}");
}

// --- Where an application ends (review major: stop tokens) ----------------

const BARS: &str = "notation \"|\" a \"|\" => abs a";

#[test]
fn an_argument_may_start_with_a_declared_leading_token() {
    // Lean: `f |a|` is `f` applied to `|a|` once `|` starts a term.
    let e = term_after(BARS, "f |a|").expect("parses");
    let (head, args) = app_parts(&e);
    assert_eq!(dotted(&head).as_deref(), Some("f"));
    assert_eq!(args.len(), 1);
    assert!(is_notation(&args[0], "|"), "{e:?}");
    let e = term_after(BARS, "f |a| |b|").expect("parses");
    assert_eq!(app_parts(&e).1.len(), 2, "{e:?}");
    assert!(term_after(BARS, "|a| + b").is_ok());
}

#[test]
fn match_alternatives_break_as_in_lean_once_bar_starts_a_term() {
    // Without the notation, `|` ends the right-hand side of an alternative.
    let plain = "def t (x : Nat) : Nat := match x with | 0 => f | _ => g\n";
    let (_, errors) = parse_file(plain);
    assert!(errors.is_empty(), "{errors:?}");
    // With it, Lean reads `f | _ => g` as an application and fails
    // ("expected '|'"); so does OxiLean.
    let (_, errors) = parse_file(&format!("{BARS}\n{plain}"));
    assert!(!errors.is_empty(), "Lean rejects this match");
}

// --- The extent of a notation command (review major) -----------------------

#[test]
fn a_notation_whose_rhs_stops_early_is_an_error_and_registers_nothing() {
    let (decls, errors) = parse_file("notation \"FOO\" => f )\ndef x := FOO\n");
    assert!(
        !errors.is_empty(),
        "the right-hand side must end the command"
    );
    assert_eq!(
        value_of(&decls, "x").as_ref().and_then(dotted).as_deref(),
        Some("FOO"),
        "nothing registered: FOO is a name"
    );
    // A right-hand side followed by the next command is fine.
    let (decls, errors) = parse_file("notation \"FOO\" => f\n#check FOO\ndef x := FOO\n");
    assert!(errors.is_empty(), "{errors:?}");
    assert!(value_of(&decls, "x").is_some_and(|e| is_notation(&e, "FOO")));
}

// --- Hygiene of expansions (review major) ----------------------------------

fn expansion(pre: &str, term: &str) -> Result<SurfaceExpr, String> {
    let e = term_after(pre, term).map_err(|e| e.join("; "))?;
    match e {
        SurfaceExpr::Notation(app) => app.expand().map(|l: Located<SurfaceExpr>| l.value),
        other => Err(format!("not a notation: {other:?}")),
    }
}

#[test]
fn binders_of_an_expansion_are_hygienic() {
    // `notation "K" y => fun x => y`: `K x` is `fun x✝ => x`, the argument
    // `x` is not captured (Lean: `(K y) 5 = y`).
    let pre = "notation \"K\" y => fun x => y";
    let e = expansion(pre, "K x").expect("expands");
    match &e {
        SurfaceExpr::Lam(bs, body) => {
            assert_eq!(bs[0].name, "x\u{271d}");
            assert_eq!(dotted(&body.value).as_deref(), Some("x"));
        }
        other => panic!("expected a lambda, got {other:?}"),
    }
}

#[test]
fn a_binder_placeholder_takes_the_argument_name() {
    let pre = "notation \"N\" x \",\" b => fun x => b";
    let e = expansion(pre, "N z, z").expect("expands");
    match &e {
        SurfaceExpr::Lam(bs, body) => {
            assert_eq!(bs[0].name, "z");
            assert_eq!(dotted(&body.value).as_deref(), Some("z"));
        }
        other => panic!("expected a lambda, got {other:?}"),
    }
    // A binder placeholder given a term that is not a name is an error.
    assert!(expansion(pre, "N (f z), z").is_err());
}

#[test]
fn a_placeholder_inside_an_interpolated_string_is_an_error() {
    // The interpolation is kept as tokens: substituting into it is not
    // possible, so the expansion is an error rather than a silent capture.
    let pre = "notation \"S\" x => s!\"{x}\"";
    let r = expansion(pre, "S a");
    assert!(r.is_err(), "{r:?}");
}

// --- Scope commands (review majors: open, scope leak, `end` names) --------

const SCOPED: &str = "namespace A.B\nscoped infixl:70 \" \u{229b} \" => star\nend A.B";

fn uses_star(pre: &str) -> bool {
    uses_star_in(pre, "")
}

fn uses_star_in(pre: &str, post: &str) -> bool {
    term_in(pre, "a \u{229b} b", post).is_ok_and(|e| is_notation(&e, "\u{229b}"))
}

#[test]
fn open_resolves_relative_to_the_current_namespace() {
    assert!(!uses_star(SCOPED));
    assert!(uses_star_in(
        &format!("{SCOPED}\nnamespace A\nopen B"),
        "end A"
    ));
    assert!(!uses_star(&format!("{SCOPED}\nnamespace A\nopen B\nend A")));
    assert!(uses_star(&format!("{SCOPED}\nopen A.B")));
    // `open Outer Inner`: each name is resolved after the ones before it.
    assert!(uses_star(&format!("{SCOPED}\nopen A B")));
}

#[test]
fn open_forms_that_activate_and_those_that_do_not() {
    let pre = "namespace C\nscoped infixl:70 \" \u{229a} \" => mul\nend C";
    let star_in = |extra: &str, post: &str| {
        term_in(&format!("{pre}\n{extra}"), "a \u{229a} b", post)
            .is_ok_and(|e| is_notation(&e, "\u{229a}"))
    };
    let star = |extra: &str| star_in(extra, "");
    assert!(!star("open C (mul)"));
    assert!(!star("open C renaming mul \u{2192} mul2"));
    assert!(star("open C hiding mul"));
    assert!(star("open scoped C"));
    assert!(star_in("section\nopen C", "end"));
    assert!(!star("section\nopen C\nend"));
}

#[test]
fn open_in_lasts_for_one_command() {
    let src = format!("{SCOPED}\nopen A.B in\ndef u := a \u{229b} b\ndef t := a \u{229b} b\n");
    let (decls, errors) = parse_file(&src);
    assert!(
        value_of(&decls, "u").is_some_and(|e| is_notation(&e, "\u{229b}")),
        "{decls:?}"
    );
    assert!(!errors.is_empty(), "`a ⊛ b` after the command is an error");
}

#[test]
fn a_namespace_is_closed_one_component_at_a_time() {
    // Lean: `namespace X.Y … end Y … end X` is valid.
    let src = "namespace X.Y\nscoped infixl:70 \" \u{2299} \" => star\n\
               def u := a \u{2299} b\nend Y\ndef v := 1\nend X\n";
    let (decls, errors) = parse_file(src);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(value_of(&decls, "u").is_some_and(|e| is_notation(&e, "\u{2299}")));
    assert!(value_of(&decls, "v").is_some());
    match decls.as_slice() {
        [Decl::Namespace { name, decls }] => {
            assert_eq!(name, "X");
            assert!(decls
                .iter()
                .any(|d| matches!(&d.value, Decl::Namespace { name, .. } if name == "Y")));
        }
        other => panic!("expected one namespace X, got {other:?}"),
    }
    // Closed at once, it is one node `X.Y`.
    let (decls, errors) = parse_file("namespace X.Y\ndef v := 1\nend X.Y\n");
    assert!(errors.is_empty(), "{errors:?}");
    assert!(matches!(decls.as_slice(), [Decl::Namespace { name, .. }] if name == "X.Y"));
}

#[test]
fn a_wrong_end_name_is_an_error() {
    let (_, errors) = parse_file("namespace X\ndef v := 1\nend Y\n");
    assert!(
        errors.iter().any(|e| e.contains("name mismatch")),
        "{errors:?}"
    );
    let (_, errors) = parse_file("namespace X\ndef v := 1\nend\n");
    assert!(
        errors.iter().any(|e| e.contains("name is missing")),
        "{errors:?}"
    );
    let (_, errors) = parse_file("end X\n");
    assert!(!errors.is_empty());
}

#[test]
fn scoped_notations_do_not_leak_past_a_block_that_failed() {
    // A declaration in the namespace fails; its `end` still closes the scope.
    let src = "namespace S\nscoped infixl:70 \" \u{229e} \" => star\n\
               def bad := (\nend S\ndef t := a \u{229e} b\n";
    let (decls, errors) = parse_file(src);
    assert!(!errors.is_empty());
    assert!(
        !value_of(&decls, "t").is_some_and(|e| is_notation(&e, "\u{229e}")),
        "the scoped notation leaked past `end S`"
    );
}

#[test]
fn literals_lean_has_and_one_it_reads_bigger() {
    assert!(matches!(
        term_after("", "1.5"),
        Ok(SurfaceExpr::Lit(Literal::Float(_)))
    ));
    assert!(matches!(
        term_after("", "'a'"),
        Ok(SurfaceExpr::Lit(Literal::Char('a')))
    ));
    assert!(matches!(
        term_after("", "18446744073709551615"),
        Ok(SurfaceExpr::Lit(Literal::Nat(u64::MAX)))
    ));
    // Beyond 64 bits: an error, not a wrong value.
    assert!(term_after("", "18446744073709551616").is_err());
}

#[test]
fn a_doc_comment_may_precede_a_notation_command() {
    // f10: valid Lean.
    let src = "/-- doc -/\ninfixl:65 \" \u{229e} \" => add2\n/-- d -/\ndef t := a \u{229e} b\n";
    let (decls, errors) = parse_file(src);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(value_of(&decls, "t").is_some_and(|e| is_notation(&e, "\u{229e}")));
    // Before `namespace` it is an error, as in Lean.
    let (_, errors) = parse_file("/-- doc -/\nnamespace N\nend N\n");
    assert!(!errors.is_empty());
}
