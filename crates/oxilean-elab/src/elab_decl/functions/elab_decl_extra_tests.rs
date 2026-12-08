//! More tests of the declaration elaborator (`super`).

use super::*;
use crate::elab_decl::*;
fn make_theorem(name: &str) -> PendingDecl {
    PendingDecl::Theorem {
        name: Name::str(name),
        ty: Expr::Sort(Level::zero()),
        proof: Expr::Sort(Level::zero()),
        attrs: vec![],
    }
}
fn make_sorry_theorem(name: &str) -> PendingDecl {
    PendingDecl::Theorem {
        name: Name::str(name),
        ty: Expr::Sort(Level::zero()),
        proof: sorry_term(),
        attrs: vec![],
    }
}
fn make_def(name: &str) -> PendingDecl {
    PendingDecl::Definition {
        name: Name::str(name),
        ty: Expr::Sort(Level::zero()),
        val: Expr::Sort(Level::zero()),
        attrs: vec![],
    }
}
fn make_axiom(name: &str) -> PendingDecl {
    PendingDecl::Axiom {
        name: Name::str(name),
        ty: Expr::Sort(Level::zero()),
        attrs: vec![],
    }
}
fn make_inductive(name: &str, num_ctors: usize) -> PendingDecl {
    let ctors: Vec<(Name, Expr)> = (0..num_ctors)
        .map(|i| (Name::str(format!("ctor{}", i)), Expr::Sort(Level::zero())))
        .collect();
    PendingDecl::Inductive {
        name: Name::str(name),
        ty: Expr::Sort(Level::zero()),
        ctors,
        attrs: vec![],
    }
}
#[test]
fn test_validator_clean_theorem() {
    let mut v = DeclValidator::new();
    v.validate(&make_theorem("thm1"));
    assert!(!v.has_errors());
    assert!(!v.has_warnings());
}
#[test]
fn test_validator_sorry_theorem() {
    let mut v = DeclValidator::new();
    v.validate(&make_sorry_theorem("thm1"));
    assert!(!v.has_errors());
    assert!(v.has_warnings());
    assert!(v
        .warnings
        .iter()
        .any(|w| matches!(w, ValidationWarning::SorryProof(_))));
}
#[test]
fn test_validator_no_constructors() {
    let mut v = DeclValidator::new();
    v.validate(&make_inductive("Empty", 0));
    assert!(v.has_errors());
    assert!(v
        .errors
        .iter()
        .any(|e| matches!(e, ValidationError::NoConstructors(_))));
}
#[test]
fn test_validator_many_constructors() {
    let mut v = DeclValidator::new();
    v.validate(&make_inductive("Big", 70));
    assert!(!v.has_errors());
    assert!(v.has_warnings());
}
#[test]
fn test_validator_clear() {
    let mut v = DeclValidator::new();
    v.validate(&make_sorry_theorem("t"));
    assert!(v.has_warnings());
    v.clear();
    assert!(!v.has_warnings());
}
#[test]
fn test_validation_error_display_empty_name() {
    let e = ValidationError::EmptyName;
    assert!(!e.to_string().is_empty());
}
#[test]
fn test_validation_error_display_trivial_proof() {
    let e = ValidationError::TrivialProof(Name::str("foo"));
    assert!(e.to_string().contains("foo"));
}
#[test]
fn test_validation_warning_sorry() {
    let w = ValidationWarning::SorryProof(Name::str("t"));
    assert!(w.to_string().contains("sorry"));
}
#[test]
fn test_validation_warning_missing_annotation() {
    let w = ValidationWarning::MissingAnnotation(Name::str("x"));
    assert!(w.to_string().contains("x"));
}
#[test]
fn test_repo_empty() {
    let repo = DeclRepository::new();
    assert!(repo.is_empty());
    assert_eq!(repo.len(), 0);
}
#[test]
fn test_repo_insert_and_get() {
    let mut repo = DeclRepository::new();
    let d = make_def("myDef");
    assert!(repo.insert(d));
    assert!(repo.get(&Name::str("myDef")).is_some());
}
#[test]
fn test_repo_insert_duplicate() {
    let mut repo = DeclRepository::new();
    assert!(repo.insert(make_def("foo")));
    assert!(!repo.insert(make_def("foo")));
}
#[test]
fn test_repo_contains() {
    let mut repo = DeclRepository::new();
    repo.insert(make_axiom("ax1"));
    assert!(repo.contains(&Name::str("ax1")));
    assert!(!repo.contains(&Name::str("ax2")));
}
#[test]
fn test_repo_names() {
    let mut repo = DeclRepository::new();
    repo.insert(make_def("a"));
    repo.insert(make_def("b"));
    let names = repo.names();
    assert_eq!(names.len(), 2);
}
#[test]
fn test_repo_drain() {
    let mut repo = DeclRepository::new();
    repo.insert(make_def("x"));
    let drained = repo.drain();
    assert_eq!(drained.len(), 1);
    assert!(repo.is_empty());
}
#[test]
fn test_repo_iter() {
    let mut repo = DeclRepository::new();
    repo.insert(make_def("p"));
    repo.insert(make_theorem("q"));
    let count = repo.iter().count();
    assert_eq!(count, 2);
}
#[test]
fn test_filter_all_accepts_everything() {
    let f = DeclFilter::all();
    assert!(f.accepts(&make_def("d")));
    assert!(f.accepts(&make_theorem("t")));
    assert!(f.accepts(&make_axiom("a")));
    assert!(f.accepts(&make_inductive("I", 1)));
}
#[test]
fn test_filter_theorems_only() {
    let f = DeclFilter::theorems_only();
    assert!(!f.accepts(&make_def("d")));
    assert!(f.accepts(&make_theorem("t")));
    assert!(!f.accepts(&make_axiom("a")));
}
#[test]
fn test_filter_definitions_only() {
    let f = DeclFilter::definitions_only();
    assert!(f.accepts(&make_def("d")));
    assert!(!f.accepts(&make_theorem("t")));
}
#[test]
fn test_filter_simp_lemmas() {
    let f = DeclFilter::simp_lemmas();
    assert!(!f.accepts(&make_theorem("t")));
    let simp_thm = PendingDecl::Theorem {
        name: Name::str("simp_t"),
        ty: Expr::Sort(Level::zero()),
        proof: Expr::Sort(Level::zero()),
        attrs: vec![oxilean_parse::AttributeKind::Simp],
    };
    assert!(f.accepts(&simp_thm));
}
#[test]
fn test_decl_stats_empty() {
    let stats = DeclStats::from_decls(&[]);
    assert_eq!(stats.total(), 0);
}
#[test]
fn test_decl_stats_mixed() {
    let decls = vec![
        make_def("d1"),
        make_def("d2"),
        make_theorem("t1"),
        make_sorry_theorem("t_sorry"),
        make_axiom("ax1"),
        make_inductive("I", 2),
    ];
    let stats = DeclStats::from_decls(&decls);
    assert_eq!(stats.definition_count, 2);
    assert_eq!(stats.theorem_count, 2);
    assert_eq!(stats.axiom_count, 1);
    assert_eq!(stats.inductive_count, 1);
    assert_eq!(stats.sorry_count, 1);
    assert_eq!(stats.total(), 6);
}
#[test]
fn test_namespace_manager_root() {
    let ns = NamespaceManager::new();
    assert!(ns.is_root());
    assert_eq!(ns.depth(), 0);
    assert_eq!(ns.current(), "");
}
#[test]
fn test_namespace_manager_push_pop() {
    let mut ns = NamespaceManager::new();
    ns.push("Mathlib");
    assert_eq!(ns.current(), "Mathlib");
    assert_eq!(ns.depth(), 1);
    ns.push("Data");
    assert_eq!(ns.current(), "Mathlib.Data");
    ns.pop();
    assert_eq!(ns.current(), "Mathlib");
}
#[test]
fn test_namespace_manager_qualify_root() {
    let ns = NamespaceManager::new();
    assert_eq!(ns.qualify("foo"), Name::str("foo"));
}
#[test]
fn test_namespace_manager_qualify_nested() {
    let mut ns = NamespaceManager::new();
    ns.push("Algebra");
    ns.push("Group");
    let qualified = ns.qualify("mul_comm");
    assert_eq!(qualified, Name::str("Algebra.Group.mul_comm"));
}
#[test]
fn test_pipeline_empty() {
    let p = DeclPipeline::new();
    let d = make_def("x");
    assert!(p.run(d).is_some());
    assert_eq!(p.stage_count(), 0);
}
#[test]
fn test_pipeline_identity_stage() {
    let mut p = DeclPipeline::new();
    p.add_stage(Some);
    let d = make_def("x");
    assert!(p.run(d).is_some());
}
#[test]
fn test_pipeline_drop_stage() {
    let mut p = DeclPipeline::new();
    p.add_stage(|_d| None);
    let d = make_def("x");
    assert!(p.run(d).is_none());
}
#[test]
fn test_pipeline_run_all() {
    let mut p = DeclPipeline::new();
    p.add_stage(|d| if d.is_theorem() { Some(d) } else { None });
    let decls = vec![make_def("d"), make_theorem("t"), make_axiom("a")];
    let result = p.run_all(decls);
    assert_eq!(result.len(), 1);
    assert!(result[0].is_theorem());
}
#[test]
fn test_pipeline_multiple_stages() {
    let mut p = DeclPipeline::new();
    p.add_stage(Some);
    p.add_stage(Some);
    assert_eq!(p.stage_count(), 2);
    assert!(p.run(make_def("x")).is_some());
}
#[test]
fn test_expr_contains_sorry_false() {
    let e = Expr::Const(Name::str("Nat"), vec![]);
    assert!(!expr_contains_sorry(&e));
}
#[test]
fn test_expr_contains_sorry_true() {
    let e = sorry_term();
    assert!(expr_contains_sorry(&e));
}
#[test]
fn test_expr_contains_sorry_nested() {
    let e = Expr::App(
        Node::new(Expr::Const(Name::str("f"), vec![])),
        Node::new(sorry_term()),
    );
    assert!(expr_contains_sorry(&e));
}

/// A sorry as the elaborator makes it (`sorryAx (∀ tag, Prop) false tag`).
fn sorry_term() -> Expr {
    crate::admit::mk_unique_sorry(
        &Expr::Sort(Level::zero()),
        Some(Level::succ(Level::zero())),
        false,
        crate::admit::tag_literal(None, None, 1),
    )
}

#[test]
fn test_expr_contains_sorry_ignores_a_constant_named_sorry() {
    assert!(!expr_contains_sorry(&Expr::Const(
        Name::str("sorry"),
        vec![]
    )));
}
