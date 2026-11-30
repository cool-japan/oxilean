//! Elaboration of the `structure`, `class`, `class inductive`,
//! `class abbrev`, `inductive` and `alias` forms: the old forms elaborate
//! as before, the new information is used or rejected explicitly.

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
        Err(DeclElabError::UnsupportedDecl(msg)) => {
            assert!(msg.contains(needle), "`{src}`: unexpected message `{msg}`")
        }
        other => panic!("`{src}`: expected UnsupportedDecl, got {other:?}"),
    }
}

// ------------------------------------------------------------- structure

#[test]
fn legacy_structure_elaborates_as_before() {
    let pending = elab("structure Point where x : Nat y : Nat").expect("structure");
    assert!(pending.is_axiom());
    assert_eq!(pending.name(), &Name::str("Point"));
    // Same sort as the old stub: fields of an empty environment fail to
    // elaborate, which leaves the default `Type`.
    assert_eq!(pending.ty(), &Expr::Sort(Level::succ(Level::zero())));
}

#[test]
fn legacy_universe_list_after_the_name_elaborates_as_before() {
    // `{u}` right after the name is a universe list, as before, so the
    // stubs do not see a parameter.
    let pending = elab("structure S {u} where x : Sort u").expect("structure");
    assert!(pending.is_axiom());
    assert!(elab("inductive T {u} : Sort u")
        .expect("inductive")
        .is_inductive());
}

#[test]
fn legacy_structure_extends_plain_name_is_ignored_as_before() {
    assert!(elab("structure C extends Point where c : Nat").is_ok());
}

#[test]
fn structure_result_sort_is_used() {
    let pending = elab("structure P : Prop where").expect("structure");
    assert_eq!(pending.ty(), &Expr::Sort(Level::zero()));
}

#[test]
fn structure_field_binders_and_groups_are_used() {
    assert!(elab("structure S where (a b : Prop) (f (x : Prop) : x)").is_ok());
}

#[test]
fn structure_unsupported_parts_are_explicit_errors() {
    assert_unsupported(
        "structure S (n : Nat) where x : Nat",
        "structure parameters",
    );
    assert_unsupported("structure S extends P Nat where", "structure parents");
    assert_unsupported("structure S extends toP : P where", "structure parents");
    assert_unsupported("structure S where mk' :: (x : Nat)", "constructor names");
    assert_unsupported("structure S where (private x : Nat)", "private fields");
    assert_unsupported(
        "structure S where {x : Nat}",
        "implicit and instance fields",
    );
    assert_unsupported(
        "structure S extends P where (x := 0)",
        "default-value overrides",
    );
    assert_unsupported(
        "structure S where x : Nat\nderiving Repr",
        "deriving clauses",
    );
}

// ----------------------------------------------------------------- class

#[test]
fn legacy_class_elaborates_as_before() {
    let pending = elab("class Functor extends Inhabited where map : Nat").expect("class");
    assert!(pending.is_axiom());
    assert_eq!(pending.ty(), &Expr::Sort(Level::succ(Level::zero())));
}

#[test]
fn class_unsupported_parts_are_explicit_errors() {
    assert_unsupported("class C (α : Type) where op : α", "class parameters");
    assert_unsupported("class C : Prop where", "class result sorts");
    assert_unsupported("class abbrev C : Type := A, B", "class abbrev");
}

// ------------------------------------------------------------- inductive

#[test]
fn legacy_inductive_elaborates_as_before() {
    let pending = elab("inductive E : Prop").expect("inductive");
    assert!(pending.is_inductive());
}

#[test]
fn inductive_constructor_binders_are_folded_into_the_type() {
    match elab("inductive T : Prop | c (h : Prop) : Prop").expect("inductive") {
        PendingDecl::Inductive { ctors, .. } => assert!(ctors[0].1.is_pi()),
        other => panic!("expected Inductive, got {other:?}"),
    }
}

#[test]
fn class_inductive_carries_the_class_attribute() {
    match elab("class inductive C : Prop").expect("class inductive") {
        PendingDecl::Inductive { attrs, .. } => {
            assert_eq!(attrs, vec![AttributeKind::Instance])
        }
        other => panic!("expected Inductive, got {other:?}"),
    }
}

#[test]
fn inductive_unsupported_parts_are_explicit_errors() {
    assert_unsupported("inductive T where | a | b", "without a result type");
    assert_unsupported(
        "inductive T : Prop | protected c : Prop",
        "protected constructors",
    );
    assert_unsupported(
        "inductive T : Type | a : Nat\nderiving Repr",
        "deriving clauses",
    );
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
    assert!(matches!(
        elab("alias a := nowhere"),
        Err(DeclElabError::ElabError(_))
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
