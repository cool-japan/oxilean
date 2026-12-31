//! The text `laws.txt` and the functions it states, against the kernel's
//! arithmetic. What the judgement does with declarations is tested from
//! outside: `tests/literal_judgement.rs`, and with the declarations of Lean's
//! library in `oxilean-verify`.

use super::laws::{own_name, Item, Laws};
use super::proofs::BUDGET;
use super::{concerns, LiteralFacts, LiteralOp};
use crate::bignat::BigNat;
use crate::check::check_constant_info;
use crate::declaration::{ConstantInfo, ConstantVal, DefinitionSafety, DefinitionVal};
use crate::inductive::{add_inductive_family, InductiveSpec};
use crate::reduce::{eval_nat_binop, eval_nat_cmp, ReducibilityHint};
use crate::{BinderInfo, Environment, Expr, KernelEnv, Level, Literal, Name, Node, Reducer};

fn constant(name: Name) -> Expr {
    Expr::Const(name, Vec::new())
}

fn component(namespace: &str, leaf: &str) -> Name {
    Name::str(namespace).append_str(leaf)
}

/// `Nat` and `Bool` as Lean declares them, and nothing else.
fn numbers_and_truth() -> Environment {
    let mut env = Environment::new();
    let type_of_types = Expr::Sort(Level::succ(Level::zero()));
    let nat = constant(Name::str("Nat"));
    let boolean = constant(Name::str("Bool"));
    let succ = Expr::Pi(
        BinderInfo::Default,
        Name::str("n"),
        Node::new(nat.clone()),
        Node::new(nat.clone()),
    );
    for (name, constructors) in [
        ("Nat", vec![("zero", nat), ("succ", succ)]),
        ("Bool", vec![("false", boolean.clone()), ("true", boolean)]),
    ] {
        let constructors = constructors
            .into_iter()
            .map(|(leaf, ty)| (component(name, leaf), ty))
            .collect();
        let spec = InductiveSpec::new(Name::str(name), type_of_types.clone(), constructors);
        add_inductive_family(&mut env, Vec::new(), 0, vec![spec])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    env
}

/// The functions of the text, checked, in an environment that computes no
/// operation on literals but `Nat.succ`.
fn functions() -> Environment {
    let mut env = numbers_and_truth();
    let laws = Laws::read().unwrap_or_else(|e| panic!("{e}"));
    for leaf in laws.names() {
        let parsed = laws.item(leaf).unwrap_or_else(|e| panic!("{e}"));
        let Item::Definition { ty, value } = parsed.item else {
            break;
        };
        let name = own_name(leaf);
        let definition = ConstantInfo::Definition(DefinitionVal {
            all: vec![name.clone()],
            common: ConstantVal {
                name,
                level_params: Vec::new(),
                ty,
            },
            value,
            hints: ReducibilityHint::Regular(0),
            safety: DefinitionSafety::Safe,
        });
        check_constant_info(&mut env, definition).unwrap_or_else(|e| panic!("%{leaf}: {e}"));
    }
    env
}

/// What the kernel computes for `op a b`, from the table its reducer uses;
/// `None` for a result that is too large for it.
fn arithmetic(op: LiteralOp, a: u64, b: u64) -> Option<Result<BigNat, bool>> {
    let (op, a, b) = (op.name().to_string(), BigNat::from(a), BigNat::from(b));
    let number = eval_nat_binop(&op, &a, &b).map(Ok);
    number.or_else(|| eval_nat_cmp(&op, &a, &b).map(Err))
}

/// The number `e` reduces to, counted constructor by constructor.
fn count(reducer: &mut Reducer, env: &Environment, e: Expr) -> u64 {
    let (mut e, mut n) = (e, 0);
    loop {
        match reducer.whnf_env(&e, env) {
            Expr::Lit(Literal::Nat(k)) => {
                return n + k.to_u64().unwrap_or_else(|| panic!("too large: {k:?}"));
            }
            Expr::App(f, x) if *f == constant(component("Nat", "succ")) => {
                e = (*x).clone();
                n += 1;
            }
            Expr::Const(zero, _) if zero == component("Nat", "zero") => return n,
            other => panic!("not a number: {other:?}"),
        }
    }
}

/// The functions of the text and the kernel's arithmetic are the same
/// function. The reason stands beside each of them in the text; this is the
/// check that the reason is about the function that is written there, at the
/// corners (0, 1, equal, one apart, powers of two and their neighbours) and
/// on every small pair.
#[test]
fn the_functions_of_the_text_are_the_kernels_arithmetic() {
    // A number that is built constructor by constructor is as deep as it is
    // large: more than the stack of a test thread holds without optimisation.
    let work = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(compare_the_functions_with_the_arithmetic)
        .unwrap_or_else(|e| panic!("no thread: {e}"));
    if let Err(panic) = work.join() {
        std::panic::resume_unwind(panic);
    }
}

fn compare_the_functions_with_the_arithmetic() {
    let env = functions();
    let mut pairs: Vec<(u64, u64)> = (0..=9).flat_map(|a| (0..=9).map(move |b| (a, b))).collect();
    let corners = [0, 1, 2, 15, 16, 17, 31, 32, 33, 60];
    pairs.extend(corners.iter().flat_map(|a| corners.map(|b| (*a, b))));
    for op in LiteralOp::OF_LEAN {
        let f = constant(own_name(op.parts().1));
        let mut compared = 0;
        for (a, b) in &pairs {
            let small = |n: &BigNat| n.to_u64().is_some_and(|n| n <= 600);
            let wanted = match arithmetic(op, *a, *b) {
                Some(Ok(n)) if !small(&n) => continue,
                None => continue,
                Some(wanted) => wanted,
            };
            let applied = [a, b].into_iter().fold(f.clone(), |f, n| {
                Expr::App(Node::new(f), Node::new(Expr::Lit(Literal::nat(*n))))
            });
            let mut reducer = Reducer::new();
            match wanted {
                Ok(wanted) => {
                    let got = count(&mut reducer, &env, applied);
                    assert_eq!(wanted.to_u64(), Some(got), "{op:?} {a} {b}");
                }
                Err(wanted) => {
                    let leaf = if wanted { "true" } else { "false" };
                    let got = reducer.whnf_env(&applied, &env);
                    assert_eq!(got, constant(component("Bool", leaf)), "{op:?} {a} {b}");
                }
            }
            compared += 1;
        }
        // No operation is passed over because the table does not have it.
        assert!(compared >= 50, "{op:?}: {compared}");
    }
}

/// Every item of the text can be read, and every operation has its function
/// and its law there.
#[test]
fn the_text_is_complete() {
    let laws = Laws::read().unwrap_or_else(|e| panic!("{e}"));
    let names = laws.names();
    for leaf in &names {
        if let Err(e) = laws.item(leaf) {
            panic!("{e}");
        }
    }
    for op in LiteralOp::OF_LEAN {
        let leaf = op.parts().1;
        assert!(names.contains(&leaf), "{op:?} has no function");
        assert!(
            names.contains(&format!("{leaf}_eq").as_str()),
            "{op:?} has no law"
        );
    }
}

/// A name is compared by its components: the one-component name that is
/// printed the same is another name.
#[test]
fn a_name_that_only_prints_like_an_operation_concerns_nobody() {
    for op in LiteralOp::OF_LEAN {
        let (namespace, leaf) = op.parts();
        assert_eq!(op.name(), component(namespace, leaf));
        assert!(concerns(&op.name()), "{op:?}");
        let flat = Name::str(format!("{namespace}.{leaf}"));
        assert_eq!(flat.to_string(), op.name().to_string());
        assert_eq!(LiteralOp::of_lean(&flat), None, "{op:?}");
        let deeper = Name::str("My").append_str(namespace).append_str(leaf);
        assert_eq!(LiteralOp::of_lean(&deeper), None, "{op:?}");
        assert_eq!(LiteralOp::spelled(&flat.to_string()), Some(op));
    }
}

/// The facts of nothing hold nowhere, and the default of the type says no
/// more.
#[test]
fn facts_that_were_not_judged_say_nothing() {
    for facts in [LiteralFacts::none(), &LiteralFacts::default()] {
        assert!(facts.check_natural_numbers().is_err());
        assert!(facts.check_strings().is_err());
        assert_eq!(facts.operations().count(), 0);
        for literal in [Literal::nat(5), Literal::Str("a".into())] {
            assert!(facts.type_of(&literal).is_err());
            assert!(facts.constants_behind(&literal).is_empty());
        }
    }
}

/// The judgement has a budget of its own. What the caller has spent, what it
/// has left and what it has latched is the same afterwards, also when the
/// work inside used its own budget up and ran into every limit.
#[test]
fn the_judgement_leaves_nothing_behind_for_its_caller() {
    use crate::fuel;
    let state = || {
        (
            fuel::used(),
            fuel::is_exhausted(),
            fuel::was_exhausted(),
            fuel::reduction_limit_hit(),
            fuel::literal_size_limit_hit(),
            fuel::reduction_cap_applies(),
        )
    };
    fuel::set_budget(Some(10_000));
    fuel::charge(1);
    fuel::set_reduction_cap(false);
    let before = state();
    let inside = fuel::aside(BUDGET, || {
        let fresh = state();
        fuel::charge(BUDGET);
        fuel::note_reduction_limit();
        fuel::note_literal_size_limit();
        (fresh, state())
    });
    let after = state();
    // What was left is left: one unit less than the rest does not spend it.
    fuel::charge(9_998);
    let nearly = fuel::is_exhausted();
    fuel::charge(1);
    let spent = fuel::is_exhausted();
    // A caller whose budget is spent does not end the work inside.
    let inside_of_spent = fuel::aside(BUDGET, fuel::is_exhausted);
    let still_spent = fuel::is_exhausted();
    fuel::set_budget(None);
    assert_eq!(inside.0, (0, false, false, false, false, true));
    assert_eq!(inside.1, (BUDGET, true, true, true, true, true));
    assert_eq!(
        (before, before),
        (after, (1, false, false, false, false, false))
    );
    assert_eq!((nearly, spent), (false, true));
    assert_eq!((inside_of_spent, still_spent), (false, true));
}

/// A deadline of the caller does not cut the work inside. (That the work does
/// not use it up is a test of [`crate::deadline`].)
#[test]
fn a_deadline_waits_for_the_judgement() {
    use std::time::Duration;
    crate::deadline::set_deadline(Some(Duration::ZERO));
    let inside = crate::fuel::aside(BUDGET, crate::fuel::is_spent);
    let after = crate::fuel::is_spent();
    crate::deadline::set_deadline(None);
    assert!(!inside, "the caller's deadline is not the judgement's");
    assert!(after, "and it is still the caller's");
}

/// The numbers and truth values of an environment replayed from declarations
/// are recognised; a string literal still has no type in it.
#[test]
fn numbers_stand_without_strings() {
    let env = numbers_and_truth();
    let facts = KernelEnv::literal_facts(&env);
    assert_eq!(facts.check_natural_numbers(), Ok(()));
    let reason = facts.check_strings().expect_err("no String");
    assert!(reason.contains("`String` is not declared"), "{reason}");
}
