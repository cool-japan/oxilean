//! An inductive declaration mentions no constant under the reserved name
//! `_nested` (Lean's `check_no_nested_aux`, `src/kernel/inductive.cpp:1210` of
//! Lean 4.37): the types of the inductive types and of the constructors are
//! asked, for constants and for the structures of projections, and nothing
//! else is.

use oxilean_kernel::{
    add_inductive_family, check_declaration, BinderInfo, Declaration, Environment, Expr,
    InductiveSpec, Level, Name, Node, ReducibilityHint,
};

/// A name of the components between the dots.
fn nm(dotted: &str) -> Name {
    Name::from_str(dotted)
}

fn constant(name: Name) -> Expr {
    Expr::Const(name, vec![])
}

fn type0() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

fn arrow(from: Expr, to: Expr) -> Expr {
    Expr::Pi(
        BinderInfo::Default,
        Name::str("a"),
        Node::new(from),
        Node::new(to),
    )
}

/// `axiom name : Type`
fn declare(env: &mut Environment, name: Name) {
    let shown = name.to_string();
    let axiom = Declaration::Axiom {
        name,
        univ_params: vec![],
        ty: type0(),
    };
    check_declaration(env, axiom).unwrap_or_else(|e| panic!("{shown}: {e}"));
}

/// `inductive name : ty | mk : field → name`, if a field is given.
fn inductive(env: &mut Environment, name: Name, ty: Expr, field: Option<Expr>) -> Option<String> {
    let constructors = field
        .map(|field| {
            let mk = name.clone().append_str("mk");
            (mk, arrow(field, constant(name.clone())))
        })
        .into_iter()
        .collect();
    let spec = InductiveSpec::new(name, ty, constructors);
    add_inductive_family(env, vec![], 0, vec![spec])
        .err()
        .map(|e| e.to_string())
}

fn refused(error: Option<String>, name: &str) {
    let error = error.unwrap_or_else(|| panic!("{name} is accepted"));
    let expected = format!("invalid declaration '{name}', it uses the reserved prefix '_nested'");
    assert!(error.contains(&expected), "{error}");
}

#[test]
fn a_constant_under_the_reserved_name_is_refused() {
    for reserved in ["_nested", "_nested.x", "_nested.List.x"] {
        let mut env = Environment::new();
        declare(&mut env, nm(reserved));
        // In the type of a constructor, however deep.
        let used = || constant(nm(reserved));
        for field in [used(), arrow(type0(), arrow(used(), type0()))] {
            let error = inductive(&mut env, nm("T"), type0(), Some(field));
            refused(error, "T.mk");
        }
        // In the type of an inductive type.
        let error = inductive(&mut env, nm("T"), arrow(used(), type0()), None);
        refused(error, "T");
        assert!(!env.contains(&nm("T")));
    }
}

/// The structure a projection reads is named without a constant.
#[test]
fn a_projection_from_a_structure_under_the_reserved_name_is_refused() {
    let mut env = Environment::new();
    declare(&mut env, nm("A"));
    let field = Expr::Proj(nm("_nested.S"), 0, Node::new(constant(nm("A"))));
    refused(inductive(&mut env, nm("T"), type0(), Some(field)), "T.mk");
}

/// The prefix is one of components, and it is asked for in an inductive
/// declaration only.
#[test]
fn nothing_else_is_refused() {
    let others = [
        nm("_nestedx"),
        nm("a._nested"),
        nm("a._nested.x"),
        Name::str("_nested.x"),
    ];
    for (i, other) in others.into_iter().enumerate() {
        let mut env = Environment::new();
        declare(&mut env, other.clone());
        let error = inductive(&mut env, nm("T"), type0(), Some(constant(other)));
        assert_eq!(error, None, "{i}");
    }

    // A declaration of another kind may mention the name.
    let mut env = Environment::new();
    declare(&mut env, nm("_nested.x"));
    let definition = Declaration::Definition {
        name: nm("d"),
        univ_params: vec![],
        ty: type0(),
        val: constant(nm("_nested.x")),
        hint: ReducibilityHint::Regular(1),
    };
    check_declaration(&mut env, definition).unwrap_or_else(|e| panic!("{e}"));

    // The name of the type itself is not asked; a constructor names it.
    let mut env = Environment::new();
    let error = inductive(&mut env, nm("_nested.E"), type0(), None);
    assert_eq!(error, None);
    declare(&mut env, nm("A"));
    let field = Some(constant(nm("A")));
    let error = inductive(&mut env, nm("_nested.F"), type0(), field);
    refused(error, "_nested.F.mk");
}
