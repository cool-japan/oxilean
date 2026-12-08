//! Tests of the declaration elaborator (`super`).

use super::*;
use crate::elab_decl::*;
use oxilean_parse::{Located, SortKind, Span, SurfaceExpr};
fn mk_span() -> Span {
    Span::new(0, 1, 1, 1)
}
fn loc<T>(v: T) -> Located<T> {
    Located::new(v, mk_span())
}
fn mk_env() -> Environment {
    Environment::new()
}
#[test]
fn test_error_display_limit() {
    let e = DeclElabError::not_elaborated("something went wrong");
    assert!(e.to_string().contains("something went wrong"));
    assert!(e.is_unsupported());
}
#[test]
fn test_pending_decl_name() {
    let pd = PendingDecl::Definition {
        name: Name::str("foo"),
        ty: Expr::Sort(Level::zero()),
        val: Expr::Lit(oxilean_kernel::Literal::nat(42)),
        attrs: vec![],
    };
    assert_eq!(pd.name(), &Name::str("foo"));
}
#[test]
fn test_pending_decl_ty() {
    let ty = Expr::Sort(Level::zero());
    let pd = PendingDecl::Axiom {
        name: Name::str("ax"),
        ty: ty.clone(),
        attrs: vec![],
    };
    assert_eq!(pd.ty(), &ty);
}
#[test]
fn test_pending_decl_kind_checks() {
    let def = PendingDecl::Definition {
        name: Name::str("d"),
        ty: Expr::Sort(Level::zero()),
        val: Expr::Sort(Level::zero()),
        attrs: vec![],
    };
    assert!(def.is_definition());
    assert!(!def.is_theorem());
    let thm = PendingDecl::Theorem {
        name: Name::str("t"),
        ty: Expr::Sort(Level::zero()),
        proof: Expr::Sort(Level::zero()),
        attrs: vec![],
    };
    assert!(thm.is_theorem());
    assert!(!thm.is_axiom());
    let ax = PendingDecl::Axiom {
        name: Name::str("a"),
        ty: Expr::Sort(Level::zero()),
        attrs: vec![],
    };
    assert!(ax.is_axiom());
    assert!(!ax.is_inductive());
    let ind = PendingDecl::Inductive {
        name: Name::str("i"),
        ty: Expr::Sort(Level::zero()),
        ctors: vec![],
        attrs: vec![],
    };
    assert!(ind.is_inductive());
    assert!(!ind.is_definition());
}
#[test]
fn test_process_no_attrs() {
    let pa = process_attributes(&[]);
    assert!(!pa.is_simp);
    assert!(!pa.is_ext);
    assert!(!pa.is_instance);
}
#[test]
fn test_process_simp_attr() {
    let pa = process_attributes(&[AttributeKind::Simp]);
    assert!(pa.is_simp);
}
#[test]
fn test_process_multiple_attrs() {
    let pa = process_attributes(&[
        AttributeKind::Simp,
        AttributeKind::Ext,
        AttributeKind::Reducible,
        AttributeKind::Inline,
        AttributeKind::Custom("my_attr".to_string()),
    ]);
    assert!(pa.is_simp);
    assert!(pa.is_ext);
    assert!(pa.is_reducible);
    assert!(pa.is_inline);
    assert_eq!(pa.custom, vec!["my_attr".to_string()]);
}
#[test]
fn test_decl_elaborator_new() {
    let env = mk_env();
    let elab = DeclElaborator::new(&env);
    assert!(elab.pending_decls().is_empty());
}
#[test]
fn test_decl_elaborator_elaborate_definition() {
    let env = mk_env();
    let mut elab = DeclElaborator::new(&env);
    let decl = Decl::Definition {
        name: "mydef".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
        val: loc(SurfaceExpr::Sort(SortKind::Prop)),
        where_clauses: vec![],
        attrs: vec![],
    };
    let result = elab.elaborate(&decl);
    assert!(result.is_ok());
    assert_eq!(elab.pending_decls().len(), 1);
}
#[test]
fn test_decl_elaborator_take_pending() {
    let env = mk_env();
    let mut elab = DeclElaborator::new(&env);
    let decl = Decl::Axiom {
        name: "ax1".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: loc(SurfaceExpr::Sort(SortKind::Prop)),
        attrs: vec![],
    };
    let _ = elab.elaborate(&decl);
    let pending = elab.take_pending();
    assert_eq!(pending.len(), 1);
    assert!(elab.pending_decls().is_empty());
}
#[test]
fn test_elaborate_definition_with_type() {
    let env = mk_env();
    let decl = Decl::Definition {
        name: "id_fn".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
        val: loc(SurfaceExpr::Sort(SortKind::Prop)),
        where_clauses: vec![],
        attrs: vec![AttributeKind::Reducible],
    };
    let result = elaborate_decl(&env, &decl).expect("elaboration should succeed");
    assert!(result.is_definition());
    assert_eq!(result.name(), &Name::str("id_fn"));
}
#[test]
fn test_elaborate_definition_without_type() {
    let env = mk_env();
    let decl = Decl::Definition {
        name: "val42".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: None,
        val: loc(SurfaceExpr::Lit(oxilean_parse::Literal::Nat(42))),
        where_clauses: vec![],
        attrs: vec![],
    };
    let result = elaborate_decl(&env, &decl).expect("elaboration should succeed");
    assert!(result.is_definition());
}
#[test]
fn test_elaborate_theorem() {
    let env = mk_env();
    let decl = Decl::Theorem {
        name: "my_thm".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: loc(SurfaceExpr::Sort(SortKind::Prop)),
        proof: loc(SurfaceExpr::Sort(SortKind::Prop)),
        where_clauses: vec![],
        attrs: vec![AttributeKind::Simp],
    };
    let result = elaborate_decl(&env, &decl).expect("elaboration should succeed");
    assert!(result.is_theorem());
    assert_eq!(result.name(), &Name::str("my_thm"));
}
#[test]
fn test_elaborate_axiom() {
    let env = mk_env();
    let decl = Decl::Axiom {
        name: "em".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: loc(SurfaceExpr::Sort(SortKind::Prop)),
        attrs: vec![],
    };
    let result = elaborate_decl(&env, &decl).expect("elaboration should succeed");
    assert!(result.is_axiom());
    assert_eq!(result.name(), &Name::str("em"));
}
#[test]
fn test_elaborate_axiom_with_univ_params() {
    let env = mk_env();
    let decl = Decl::Axiom {
        name: "choice".to_string(),
        univ_params: vec!["u".to_string()],
        binders: vec![],
        ty: loc(SurfaceExpr::Sort(SortKind::TypeU("u".to_string()))),
        attrs: vec![],
    };
    // A universe parameter is a named outcome (S1-02 of round 3), never a kernel rejection.
    match elaborate_decl(&env, &decl) {
        Err(e) => assert!(
            e.is_unsupported() && e.to_string().contains("universe parameters yet (`u`)"),
            "{e}"
        ),
        Ok(_) => panic!("`axiom choice : Type u` must be a named outcome"),
    }
}
#[test]
fn test_elaborate_inductive_simple() {
    let env = mk_env();
    let decl = Decl::Inductive {
        name: "MyBool".to_string(),
        univ_params: vec![],
        params: vec![],
        indices: vec![],
        ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
        ctors: vec![
            oxilean_parse::Constructor::typed(
                "myTrue",
                loc(SurfaceExpr::Var("MyBool".to_string())),
            ),
            oxilean_parse::Constructor::typed(
                "myFalse",
                loc(SurfaceExpr::Var("MyBool".to_string())),
            ),
        ],
        deriving: vec![],
        is_class: false,
    };
    let result = elaborate_decl(&env, &decl);
    assert!(result.is_err());
}
#[test]
fn test_elaborate_inductive_no_ctors() {
    let env = mk_env();
    let decl = Decl::Inductive {
        name: "Empty".to_string(),
        univ_params: vec![],
        params: vec![],
        indices: vec![],
        ty: Some(loc(SurfaceExpr::Sort(SortKind::Prop))),
        ctors: vec![],
        deriving: vec![],
        is_class: false,
    };
    match elaborate_decl(&env, &decl) {
        Err(e) => assert!(
            e.is_unsupported() && e.to_string().contains("`inductive` declarations"),
            "{e}"
        ),
        Ok(p) => panic!("decision D3: a named outcome, nothing added; got {p:?}"),
    }
}
#[test]
fn test_elaborate_inductive_with_params() {
    let env = mk_env();
    let decl = Decl::Inductive {
        name: "MyList".to_string(),
        univ_params: vec!["u".to_string()],
        params: vec![Binder {
            name: "a".to_string(),
            ty: Some(Box::new(loc(SurfaceExpr::Sort(SortKind::TypeU(
                "u".to_string(),
            ))))),
            info: oxilean_parse::BinderKind::Default,
        }],
        indices: vec![],
        ty: Some(loc(SurfaceExpr::Sort(SortKind::TypeU("u".to_string())))),
        ctors: vec![],
        deriving: vec![],
        is_class: false,
    };
    match elaborate_decl(&env, &decl) {
        Err(e) => assert!(
            e.is_unsupported() && e.to_string().contains("`inductive` declarations"),
            "{e}"
        ),
        Ok(p) => panic!("decision D3: a named outcome, nothing added; got {p:?}"),
    }
}
#[test]
fn test_elaborate_universe_decl() {
    let env = mk_env();
    let decl = Decl::Universe {
        names: vec!["u".to_string(), "v".to_string()],
    };
    // `universe u v` declares universe variables, no constant: no axiom `u`.
    match elaborate_decl(&env, &decl) {
        Err(e) => assert!(e.to_string().contains("declares nothing"), "{e}"),
        Ok(p) => panic!("`universe` must add nothing, got {p:?}"),
    }
}
#[test]
fn test_elaborate_universe_decl_empty() {
    let env = mk_env();
    let decl = Decl::Universe { names: vec![] };
    let result = elaborate_decl(&env, &decl);
    assert!(result.is_err());
}
#[test]
fn test_elaborate_import_unsupported() {
    let env = mk_env();
    let decl = Decl::Import {
        path: vec!["Mathlib".to_string(), "Data".to_string()],
    };
    let result = elaborate_decl(&env, &decl);
    assert!(result.is_err());
    if let Err(DeclElabError::Limit(limit)) = result {
        assert!(limit.what.contains("Mathlib.Data"));
    }
}
#[test]
fn test_elaborate_derive_unsupported() {
    let env = mk_env();
    let decl = Decl::Derive {
        instances: vec!["SomeUnknownClass".to_string()],
        type_name: "MyType".to_string(),
    };
    let result = elaborate_decl(&env, &decl);
    assert!(result.is_err());
}
#[test]
fn test_elaborate_notation_unsupported() {
    let env = mk_env();
    let decl = Decl::NotationDecl {
        kind: oxilean_parse::AstNotationKind::Infixl,
        prec: Some(65),
        name: "+".to_string(),
        notation: "HAdd.hAdd".to_string(),
    };
    let result = elaborate_decl(&env, &decl);
    assert!(result.is_ok());
}
#[test]
fn test_elaborate_mutual_block() {
    let env = mk_env();
    let decl = Decl::Mutual {
        decls: vec![
            loc(Decl::Definition {
                name: "even".to_string(),
                univ_params: vec![],
                binders: vec![],
                ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
                val: loc(SurfaceExpr::Lit(oxilean_parse::Literal::Nat(0))),
                where_clauses: vec![],
                attrs: vec![],
            }),
            loc(Decl::Definition {
                name: "odd".to_string(),
                univ_params: vec![],
                binders: vec![],
                ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
                val: loc(SurfaceExpr::Lit(oxilean_parse::Literal::Nat(1))),
                where_clauses: vec![],
                attrs: vec![],
            }),
        ],
    };
    match elaborate_decl(&env, &decl) {
        Err(e) => assert!(
            e.is_unsupported() && e.to_string().contains("`mutual` blocks"),
            "{e}"
        ),
        Ok(p) => panic!("decision D3: a named outcome, nothing added; got {p:?}"),
    }
}
#[test]
fn test_elaborate_mutual_block_empty() {
    let env = mk_env();
    let decl = Decl::Mutual { decls: vec![] };
    let result = elaborate_decl(&env, &decl);
    assert!(result.is_err());
}
#[test]
fn test_elaborate_definition_with_where() {
    let env = mk_env();
    let decl = Decl::Definition {
        name: "main_fn".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
        val: loc(SurfaceExpr::Lit(oxilean_parse::Literal::Nat(99))),
        where_clauses: vec![WhereClause {
            name: "helper".to_string(),
            params: vec![],
            ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
            val: loc(SurfaceExpr::Lit(oxilean_parse::Literal::Nat(1))),
        }],
        attrs: vec![],
    };
    let result = elaborate_decl(&env, &decl).expect("elaboration should succeed");
    assert!(result.is_definition());
}
#[test]
fn test_elaborate_theorem_with_where() {
    let env = mk_env();
    let decl = Decl::Theorem {
        name: "thm_with_lemma".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: loc(SurfaceExpr::Sort(SortKind::Prop)),
        proof: loc(SurfaceExpr::Sort(SortKind::Prop)),
        where_clauses: vec![WhereClause {
            name: "lemma1".to_string(),
            params: vec![],
            ty: Some(loc(SurfaceExpr::Sort(SortKind::Prop))),
            val: loc(SurfaceExpr::Sort(SortKind::Prop)),
        }],
        attrs: vec![],
    };
    let result = elaborate_decl(&env, &decl).expect("elaboration should succeed");
    assert!(result.is_theorem());
}
#[test]
fn test_elaborate_variable() {
    let env = mk_env();
    let decl = Decl::Variable {
        binders: vec![Binder {
            name: "n".to_string(),
            ty: Some(Box::new(loc(SurfaceExpr::Sort(SortKind::Type)))),
            info: oxilean_parse::BinderKind::Default,
        }],
    };
    let result = elaborate_decl(&env, &decl).expect("elaboration should succeed");
    assert!(result.is_axiom());
}
#[test]
fn test_elaborate_variable_empty() {
    let env = mk_env();
    let decl = Decl::Variable { binders: vec![] };
    let result = elaborate_decl(&env, &decl);
    assert!(result.is_err());
}
#[test]
fn test_elaborate_hash_cmd() {
    let env = mk_env();
    let decl = Decl::HashCmd {
        cmd: "check".to_string(),
        arg: loc(SurfaceExpr::Sort(SortKind::Type)),
    };
    let result = elaborate_decl(&env, &decl);
    assert!(result.is_err());
    // `#check`'s term has its own function: the value and its type, nothing to declare.
    let (val, ty) = elaborate_check_term(&env, &loc(SurfaceExpr::Sort(SortKind::Type)))
        .expect("`Type` elaborates");
    assert_eq!(val, Expr::Sort(Level::succ(Level::zero())));
    assert_eq!(ty, Expr::Sort(Level::succ(Level::succ(Level::zero()))));
}
#[test]
fn test_prefix_name() {
    let pd = PendingDecl::Definition {
        name: Name::str("foo"),
        ty: Expr::Sort(Level::zero()),
        val: Expr::Sort(Level::zero()),
        attrs: vec![],
    };
    let prefixed = prefix_name(pd, "MyNs");
    assert_eq!(prefixed.name(), &Name::str("MyNs.foo"));
}
#[test]
fn test_validate_axiom_type_sort() {
    assert!(validate_axiom_type(&Expr::Sort(Level::zero())).is_ok());
}
#[test]
fn test_validate_axiom_type_pi() {
    let pi = Expr::Pi(
        oxilean_kernel::BinderInfo::Default,
        Name::str("x"),
        Node::new(Expr::Sort(Level::zero())),
        Node::new(Expr::Sort(Level::zero())),
    );
    assert!(validate_axiom_type(&pi).is_ok());
}

#[test]
fn test_where_clause_with_params() {
    let env = mk_env();
    let decl = Decl::Definition {
        name: "main_fn2".to_string(),
        univ_params: vec![],
        binders: vec![],
        ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
        val: loc(SurfaceExpr::Lit(oxilean_parse::Literal::Nat(0))),
        where_clauses: vec![WhereClause {
            name: "helper".to_string(),
            params: vec![Binder {
                name: "x".to_string(),
                ty: Some(Box::new(loc(SurfaceExpr::Sort(SortKind::Type)))),
                info: oxilean_parse::BinderKind::Default,
            }],
            ty: Some(loc(SurfaceExpr::Sort(SortKind::Type))),
            val: loc(SurfaceExpr::Lit(oxilean_parse::Literal::Nat(1))),
        }],
        attrs: vec![],
    };
    let result = elaborate_decl(&env, &decl).expect("elaboration should succeed");
    assert!(result.is_definition());
}
#[test]
fn test_elaborate_structure_is_a_named_outcome() {
    let env = mk_env();
    let decl = Decl::Structure {
        name: "Point".to_string(),
        univ_params: vec![],
        params: vec![],
        ty: None,
        extends: vec![],
        ctor: None,
        fields: vec![],
        deriving: vec![],
    };
    match elaborate_decl(&env, &decl) {
        Err(e) => assert!(
            e.is_unsupported() && e.to_string().contains("`structure` declarations"),
            "{e}"
        ),
        Ok(p) => panic!("decision D3: a named outcome, nothing added; got {p:?}"),
    }
}
#[test]
fn test_elaborate_class_is_a_named_outcome() {
    let env = mk_env();
    let decl = Decl::ClassDecl {
        name: "Monad".to_string(),
        univ_params: vec!["u".to_string()],
        params: vec![],
        ty: None,
        extends: vec![],
        ctor: None,
        fields: vec![],
        deriving: vec![],
    };
    match elaborate_decl(&env, &decl) {
        Err(e) => assert!(
            e.is_unsupported() && e.to_string().contains("`class` declarations"),
            "{e}"
        ),
        Ok(p) => panic!("decision D3: a named outcome, nothing added; got {p:?}"),
    }
}
