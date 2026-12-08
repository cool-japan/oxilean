//! The `structure`, `class`, `class inductive`, `class abbrev`, `inductive` and `alias` forms:
//! the first four are named outcomes that add nothing (decision D3), `alias` copies its
//! target.

use super::*;
use crate::structure::{StructElabError, StructureElaborator};
use oxilean_kernel::{BinderInfo, Declaration, Environment, Expr, Level, Name};
use oxilean_parse::{AttributeKind, Decl, Lexer, Parser};

/// Parse one declaration from `src`.
fn parse(src: &str) -> Decl {
    let mut parser = Parser::new(Lexer::new(src).tokenize());
    match parser.parse_decl() {
        Ok(d) => d.value,
        Err(e) => panic!("`{src}` must parse, got {e}"),
    }
}

/// Elaborate `src` in `env`.
fn elab_in(env: &Environment, src: &str) -> Result<PendingDecl, DeclElabError> {
    elaborate_decl(env, &parse(src))
}

/// Elaborate `src` in an empty environment.
fn elab(src: &str) -> Result<PendingDecl, DeclElabError> {
    elab_in(&Environment::new(), src)
}

/// Require an `UnsupportedDecl` error whose message contains `needle`.
fn assert_unsupported(src: &str, needle: &str) {
    match elab(src) {
        Err(DeclElabError::Limit(limit)) => {
            let msg = &limit.what;
            assert!(msg.contains(needle), "`{src}`: unexpected message `{msg}`")
        }
        other => panic!("`{src}`: expected UnsupportedDecl, got {other:?}"),
    }
}

// ------------------------------------- structure, class, inductive (decision D3)

/// Every form of `structure`, `class`, `class inductive` and `inductive` is the named outcome
/// that names the construct; nothing is added (no stub axiom, no inductive type).
#[test]
fn structures_classes_and_inductives_are_named_outcomes() {
    for (src, needle) in [
        (
            "structure Point where x : Nat y : Nat",
            "`structure` declarations",
        ),
        (
            "structure S.{u} where x : Sort u",
            "`structure` declarations",
        ),
        (
            "structure C extends Point where c : Nat",
            "`structure` declarations",
        ),
        ("structure P : Prop where", "`structure` declarations"),
        (
            "structure S where (a b : Prop) (f (x : Prop) : x)",
            "`S.a`, `S.b`, `S.f`",
        ),
        (
            "structure S (n : Nat) where x : Nat",
            "`structure` declarations",
        ),
        (
            "structure S where mk' :: (x : Nat)",
            "the constructor `S.mk'`",
        ),
        (
            "structure S where x : Nat\nderiving Repr",
            "and derive Repr",
        ),
        (
            "class Functor extends Inhabited where map : Nat",
            "register the class",
        ),
        ("class C (α : Type) where op : α", "`class` declarations"),
        ("inductive E : Prop", "`inductive` declarations"),
        ("inductive T.{u} : Sort u", "`inductive` declarations"),
        (
            "inductive T : Prop | c (h : Prop) : Prop",
            "the constructor `T.c`",
        ),
        ("inductive T where | a | b", "the constructors `T.a`, `T.b`"),
        ("class inductive C : Prop", "`class inductive` declarations"),
        (
            "inductive T : Type | a : Nat\nderiving Repr",
            "and derive Repr",
        ),
    ] {
        assert_unsupported(src, needle);
    }
    // `class abbrev` keeps its own sentence.
    assert_unsupported("class abbrev C : Type := A, B", "class abbrev");
}

// ----------------------------------------------------------------- alias

#[test]
fn alias_copies_the_target() {
    let mut env = Environment::new();
    let ty = Expr::Sort(Level::param(Name::str("u")));
    let added = env.add(Declaration::Axiom {
        name: Name::str("ax"),
        univ_params: vec![Name::str("u")],
        ty: ty.clone(),
    });
    assert!(added.is_ok());
    match elab_in(&env, "alias ax' := ax").expect("alias") {
        PendingDecl::Definition {
            name, ty: t, val, ..
        } => {
            assert_eq!(name, Name::str("ax'"));
            assert_eq!(t, ty);
            assert_eq!(
                val,
                Expr::Const(Name::str("ax"), vec![Level::param(Name::str("u"))])
            );
        }
        other => panic!("expected Definition, got {other:?}"),
    }
}

#[test]
fn alias_of_an_unknown_constant_is_an_error() {
    // OxiLean does not load Lean's library: a target it does not know is a limit, not the
    // user's error.
    assert!(matches!(
        elab("alias a := nowhere"),
        Err(DeclElabError::Limit(_))
    ));
}

#[test]
fn alias_iff_is_an_explicit_error() {
    assert_unsupported("alias ⟨a, b⟩ := h", "iff aliases");
}

// ----------------------------------------------------- StructureElaborator

#[test]
fn structure_elaborator_uses_params_ctor_kinds_and_groups() {
    let env = Environment::new();
    let mut elab = StructureElaborator::new(&env);
    let decl =
        parse("structure S (n : Nat) where mk' :: (a b : Nat) [inst : Foo] (f (x : Nat) : Nat)");
    let info = elab.elaborate_structure(&decl).expect("structure");
    assert_eq!(info.params.len(), 1);
    assert_eq!(info.ctor_name, Name::str("S.mk'"));
    let names: Vec<String> = info.fields.iter().map(|f| f.name.to_string()).collect();
    assert_eq!(names, ["a", "b", "inst", "f"]);
    assert_eq!(info.fields[2].binder_info, BinderInfo::InstImplicit);
    assert!(info.fields[3].ty.is_pi());
}

#[test]
fn structure_elaborator_override_sets_an_inherited_default() {
    let env = Environment::new();
    let mut elab = StructureElaborator::new(&env);
    let parent = elab
        .elaborate_structure(&parse("structure P where (x : Nat)"))
        .expect("parent");
    elab.register_structure(parent);
    let info = elab
        .elaborate_structure(&parse("structure C extends P where (x := 0)"))
        .expect("child");
    assert!(info.fields[0].default_val.is_some());
    assert!(matches!(
        elab.elaborate_structure(&parse("structure D where (y := 0)")),
        Err(StructElabError::Other(_))
    ));
}

#[test]
fn structure_elaborator_rejects_sorts_projections_and_deriving() {
    let env = Environment::new();
    let mut elab = StructureElaborator::new(&env);
    for src in [
        "structure S : Prop where",
        "structure S extends toP : P where",
        "structure S where x : Nat\nderiving Repr",
        "structure S where (protected x : Nat)",
        "structure S (p : Nat) where mk (p) :: (x : Nat)",
    ] {
        assert!(
            matches!(
                elab.elaborate_structure(&parse(src)),
                Err(StructElabError::Other(_))
            ),
            "`{src}` must be rejected"
        );
    }
}
