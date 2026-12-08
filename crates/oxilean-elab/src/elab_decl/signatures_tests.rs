//! Declarations with binders before the colon elaborate exactly as the
//! same declarations written with the binders folded into the type (`∀`)
//! and the value (`fun`), one test per declaration kind.

use super::*;
use oxilean_kernel::{Environment, Expr};
use oxilean_parse::{Decl, Lexer, Parser};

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
    match elaborate_decl(&Environment::new(), &parse(src)) {
        Ok(p) => p,
        Err(e) => panic!("`{src}` must elaborate, got {e}"),
    }
}

/// `with_binders` and `folded` elaborate to the same pending declaration,
/// whose type is a Pi (the binders were not dropped).
fn assert_same(with_binders: &str, folded: &str) -> PendingDecl {
    assert!(
        !parse(with_binders).signature_binders().is_empty(),
        "`{with_binders}` must have binders"
    );
    let a = elab(with_binders);
    let b = elab(folded);
    assert_eq!(
        format!("{a:?}"),
        format!("{b:?}"),
        "`{with_binders}` and `{folded}` elaborate differently"
    );
    assert!(
        matches!(a.ty(), Expr::Pi(..)),
        "`{with_binders}`: expected a Pi type, got {:?}",
        a.ty()
    );
    a
}

#[test]
fn theorem_binders_fold_into_type_and_proof() {
    assert_same(
        "theorem t (p : Prop) (h : p) : p := h",
        "theorem t : forall (p : Prop) (h : p), p := fun (p : Prop) (h : p) -> h",
    );
    assert_same(
        "theorem t {p : Prop} (h : p) : p := h",
        "theorem t : forall {p : Prop} (h : p), p := fun {p : Prop} (h : p) -> h",
    );
}

#[test]
fn lemma_binders_fold_into_type_and_proof() {
    assert_same(
        "lemma t (p : Prop) (h : p) : p := h",
        "lemma t : forall (p : Prop) (h : p), p := fun (p : Prop) (h : p) -> h",
    );
}

#[test]
fn def_binders_fold_into_type_and_value() {
    assert_same(
        "def d (a : Type) : Type := a",
        "def d : forall (a : Type), Type := fun (a : Type) -> a",
    );
}

#[test]
fn abbrev_binders_fold_into_type_and_value() {
    let pending = assert_same(
        "abbrev A (a : Type) : Type := a",
        "abbrev A : forall (a : Type), Type := fun (a : Type) -> a",
    );
    assert!(matches!(pending, PendingDecl::Definition { .. }));
}

#[test]
fn opaque_binders_fold_into_type_and_value() {
    let pending = assert_same(
        "opaque o (a : Type) : Type := a",
        "opaque o : forall (a : Type), Type := fun (a : Type) -> a",
    );
    assert!(matches!(pending, PendingDecl::Opaque { .. }));
    let pending = assert_same(
        "opaque o (a : Type) : Type",
        "opaque o : forall (a : Type), Type",
    );
    assert!(matches!(pending, PendingDecl::Axiom { .. }));
}

#[test]
fn axiom_binders_fold_into_type() {
    assert_same("axiom ax (p : Prop) : p", "axiom ax : forall (p : Prop), p");
}

#[test]
fn example_binders_fold_into_type_and_value() {
    assert_same(
        "example (p : Prop) (h : p) : p := h",
        "example : forall (p : Prop) (h : p), p := fun (p : Prop) (h : p) -> h",
    );
}

#[test]
fn instance_binders_fold_into_type_and_value() {
    // Both spellings are the same declaration, and an `instance` is a named outcome (decision
    // D3 of round 3: OxiLean has no type classes): the same one for both.
    let with_binders = "instance i (a : Type) : Type := a";
    let folded = "instance i : forall (a : Type), Type := fun (a : Type) -> a";
    assert!(!parse(with_binders).signature_binders().is_empty());
    let a = elaborate_decl(&Environment::new(), &parse(with_binders)).map_err(|e| e.to_string());
    let b = elaborate_decl(&Environment::new(), &parse(folded)).map_err(|e| e.to_string());
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    assert!(
        matches!(&a, Err(m) if m.contains("`instance` declarations")),
        "{a:?}"
    );
}

#[test]
fn untyped_binders_fold_with_a_hole_type() {
    // Both spellings fold to the same declaration and fail the same way: nothing determines the
    // type of `a`. Lean 4.37 rejects `def d (a) : Type := Prop` with
    // "Failed to infer type of binder `a`" (lean.inferBinderTypeFailed); OxiLean names the
    // undetermined binder type (S2-06 of round 3) instead of handing the kernel a term with a
    // metavariable.
    let with_binders = "def d (a) : Type := Prop";
    let folded = "def d : forall (a : _), Type := fun (a : _) -> Prop";
    assert!(!parse(with_binders).signature_binders().is_empty());
    let a = elaborate_decl(&Environment::new(), &parse(with_binders)).map_err(|e| e.to_string());
    let b = elaborate_decl(&Environment::new(), &parse(folded)).map_err(|e| e.to_string());
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    match a {
        Err(msg) => assert!(
            msg.contains("could not determine the type of the binder `a`") && msg.contains("'d'"),
            "{msg}"
        ),
        Ok(p) => panic!("`{with_binders}` must be rejected, got {p:?}"),
    }
}
