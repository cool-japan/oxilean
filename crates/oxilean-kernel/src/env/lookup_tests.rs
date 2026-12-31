//! Tests of the lookup traits (wave E1, K2.b): the checker reads through
//! `&dyn KernelEnv`, a storage failure reaches the checker's error, `Checked`
//! goes in all or nothing, and the overlay answers local first.

use super::lookup::{unknown_constant, Checked, Extending, KernelEnv, KernelEnvMut};
use super::types::{EnvError, Environment};
use crate::declaration::{AxiomVal, ConstantInfo, ConstantVal};
use crate::{Expr, KernelError, Level, LiteralFacts, Name, TypeChecker};

fn axiom(name: &str, ty: Expr) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: ConstantVal {
            name: Name::str(name),
            level_params: vec![],
            ty,
        },
        is_unsafe: false,
    })
}

fn prop() -> Expr {
    Expr::Sort(Level::zero())
}

/// An environment that declares nothing and reports a storage failure, as a
/// library environment does after a lazily decoded body failed.
struct FailingEnv;

impl KernelEnv for FailingEnv {
    fn find(&self, _name: &Name) -> Option<&ConstantInfo> {
        None
    }
    fn quot_initialized(&self) -> bool {
        false
    }
    fn literal_facts(&self) -> &LiteralFacts {
        LiteralFacts::none()
    }
    fn storage_failure(&self) -> Option<String> {
        Some("module Init.Core part 2: pool index 7 out of range".to_string())
    }
}

#[test]
fn checker_reports_the_storage_failure_in_place_of_an_unknown_constant() {
    let env = FailingEnv;
    let mut tc = TypeChecker::new(&env);
    let err = tc.infer_type(&Expr::Const(Name::str("Nat"), vec![])).err();
    match err {
        Some(KernelError::Other(msg)) => {
            assert!(
                msg.contains("environment storage failure")
                    && msg.contains("pool index 7 out of range"),
                "{msg}"
            );
        }
        other => panic!("expected the storage cause, got {other:?}"),
    }
}

#[test]
fn checker_reports_an_unknown_constant_without_a_storage_failure() {
    let env = Environment::new();
    let mut tc = TypeChecker::new(&env);
    let err = tc.infer_type(&Expr::Const(Name::str("Nat"), vec![])).err();
    assert!(
        matches!(err, Some(KernelError::UnknownConstant(ref n)) if *n == Name::str("Nat")),
        "{err:?}"
    );
    assert!(matches!(
        unknown_constant(&env, &Name::str("Nat")),
        KernelError::UnknownConstant(_)
    ));
}

#[test]
fn environment_answers_through_the_trait() {
    let mut env = Environment::new();
    assert!(env.add_constant(axiom("p", prop())).is_ok());
    let dyn_env: &dyn KernelEnv = &env;
    assert!(dyn_env.contains(&Name::str("p")));
    assert_eq!(dyn_env.get_type(&Name::str("p")), Some(&prop()));
    assert!(!dyn_env.quot_initialized());
    assert!(!env.has_literal_primitives());
    assert!(dyn_env.literal_facts().check_natural_numbers().is_err());
    assert!(dyn_env.storage_failure().is_none());
    // The builtin environment's facts survive the trait.
    let mut builtin = Environment::new();
    assert!(crate::builtin::init_builtin_env(&mut builtin).is_ok());
    assert!(builtin.has_literal_primitives());
    let dyn_builtin: &dyn KernelEnv = &builtin;
    assert!(dyn_builtin.literal_facts().check_natural_numbers().is_ok());
}

#[test]
fn add_checked_is_all_or_nothing() {
    let mut env = Environment::new();
    assert!(env.add_constant(axiom("a", prop())).is_ok());
    let twice = Checked::new(vec![axiom("b", prop()), axiom("a", prop())]);
    assert!(matches!(
        KernelEnvMut::add_checked(&mut env, twice),
        Err(EnvError::DuplicateDeclaration(_))
    ));
    assert!(
        !env.contains(&Name::str("b")),
        "nothing of a refused value stays"
    );
    let repeated = Checked::new(vec![axiom("c", prop()), axiom("c", prop())]);
    assert!(KernelEnvMut::add_checked(&mut env, repeated).is_err());
    assert!(!env.contains(&Name::str("c")));
    let fine = Checked::new(vec![axiom("b", prop()), axiom("c", prop())]);
    assert_eq!(fine.constants().len(), 2);
    assert!(KernelEnvMut::add_checked(&mut env, fine).is_ok());
    assert!(env.contains(&Name::str("b")) && env.contains(&Name::str("c")));
    KernelEnvMut::mark_quot_initialized(&mut env);
    assert!(env.quot_initialized());
}

#[test]
fn check_returns_checked_and_refuses_derived_kinds() {
    let mut env = Environment::new();
    assert!(env.add_constant(axiom("p", prop())).is_ok());
    let q = axiom("q", Expr::Const(Name::str("p"), vec![]));
    let checked = crate::check::check(&env, q);
    let checked = match checked {
        Ok(c) => c,
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(checked.constants().len(), 1);
    assert!(KernelEnvMut::add_checked(&mut env, checked).is_ok());
    // A constant whose type mentions an unknown name is refused by the checker.
    let bad = axiom("r", Expr::Const(Name::str("missing"), vec![]));
    assert!(matches!(
        crate::check::check(&env, bad),
        Err(KernelError::UnknownConstant(_))
    ));
}

#[test]
fn extending_answers_local_first_and_refuses_known_names() {
    let mut env = Environment::new();
    assert!(env.add_constant(axiom("base", prop())).is_ok());
    let mut ext = Extending::new(&env);
    assert!(matches!(
        ext.add_core(axiom("base", prop())),
        Err(EnvError::DuplicateDeclaration(_))
    ));
    assert!(ext.add_core(axiom("local", prop())).is_ok());
    assert!(ext.add_core(axiom("local", prop())).is_err());
    assert!(ext.contains(&Name::str("base")) && ext.contains(&Name::str("local")));
    // The checker runs over the overlay: `t : local` types through it.
    {
        let mut tc = TypeChecker::new(&ext);
        assert!(tc
            .infer_type(&Expr::Const(Name::str("local"), vec![]))
            .is_ok());
    }
    assert_eq!(ext.local().len(), 1);
    let checked = ext.into_checked();
    assert_eq!(checked.constants()[0].name(), &Name::str("local"));
    assert!(
        !env.contains(&Name::str("local")),
        "the base is not changed"
    );
    assert!(KernelEnvMut::add_checked(&mut env, checked).is_ok());
    assert!(env.contains(&Name::str("local")));
}

#[test]
fn extending_forwards_storage_failure_and_flags() {
    let base = FailingEnv;
    let mut ext = Extending::new(&base);
    assert!(ext.storage_failure().is_some());
    assert!(!ext.quot_initialized());
    KernelEnvMut::mark_quot_initialized(&mut ext);
    assert!(ext.quot_initialized());
    let mut tc = TypeChecker::new(&ext);
    assert!(matches!(
        tc.infer_type(&Expr::Const(Name::str("x"), vec![])),
        Err(KernelError::Other(_))
    ));
}
