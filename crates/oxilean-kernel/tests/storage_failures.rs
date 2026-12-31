//! A constant whose stored body cannot be read is never "no such constant".
//!
//! A library environment reads its constants lazily ([`KernelEnv::find`]).
//! When a stored body cannot be read, `find` answers `None` and the
//! environment keeps the cause ([`KernelEnv::storage_failure`]). Read as "not
//! declared", that `None` grants something in two places at least: a field
//! whose type does not unfold is taken for a non-recursive one, and the test
//! that a safe declaration uses no unsafe constant skips the name.
//!
//! Held here over every entry point that checks against a `&dyn KernelEnv`:
//! once the environment has a storage failure, nothing is accepted, whichever
//! lookup it was that failed, and also when the same lookup would succeed the
//! next time it is made.

use std::cell::{Cell, RefCell};

use oxilean_kernel::check::{check, check_reference_safety};
use oxilean_kernel::declaration::{
    AxiomVal, ConstantInfo, ConstantVal, DefinitionSafety, DefinitionVal,
};
use oxilean_kernel::env::quot_lean::quot_constants;
use oxilean_kernel::inductive::lean::{add_inductive, Constructor, InductiveDecl, InductiveType};
use oxilean_kernel::{
    fuel, BinderInfo, Environment, Expr, KernelEnv, KernelError, Level, LiteralFacts, Name, Node,
    ReducibilityHint,
};

fn n(s: &str) -> Name {
    Name::from_str(s)
}

fn cnst(s: &str) -> Expr {
    Expr::Const(n(s), vec![])
}

fn app(f: Expr, a: Expr) -> Expr {
    Expr::App(Node::new(f), Node::new(a))
}

fn pi(name: &str, dom: Expr, cod: Expr) -> Expr {
    Expr::Pi(BinderInfo::Default, n(name), Node::new(dom), Node::new(cod))
}

fn lam(name: &str, dom: Expr, body: Expr) -> Expr {
    Expr::Lam(
        BinderInfo::Default,
        n(name),
        Node::new(dom),
        Node::new(body),
    )
}

fn type0() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

fn common(name: &str, ty: Expr) -> ConstantVal {
    ConstantVal {
        name: n(name),
        level_params: vec![],
        ty,
    }
}

fn axiom(name: &str, ty: Expr, is_unsafe: bool) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: common(name, ty),
        is_unsafe,
    })
}

fn definition(name: &str, ty: Expr, value: Expr) -> ConstantInfo {
    ConstantInfo::Definition(DefinitionVal {
        common: common(name, ty),
        value,
        hints: ReducibilityHint::Abbrev,
        safety: DefinitionSafety::Safe,
        all: vec![n(name)],
    })
}

fn block(name: &str, nparams: u64, ty: Expr, mk: Expr, is_unsafe: bool) -> InductiveDecl {
    InductiveDecl {
        lparams: vec![],
        nparams,
        types: vec![InductiveType {
            name: n(name),
            ty,
            ctors: vec![Constructor {
                name: n(&format!("{name}.mk")),
                ty: mk,
            }],
        }],
        is_unsafe,
    }
}

/// `inner`, with one lookup that cannot be served: every one of the name
/// `denied`, or the one numbered `at`, once.
struct Failing<'a> {
    inner: &'a Environment,
    denied: Option<Name>,
    at: Option<u64>,
    asked: Cell<u64>,
    cause: RefCell<Option<String>>,
}

impl<'a> Failing<'a> {
    fn new(inner: &'a Environment, denied: Option<Name>, at: Option<u64>) -> Self {
        Self {
            inner,
            denied,
            at,
            asked: Cell::new(0),
            cause: RefCell::new(None),
        }
    }
}

impl KernelEnv for Failing<'_> {
    fn find(&self, name: &Name) -> Option<&ConstantInfo> {
        let number = self.asked.get();
        self.asked.set(number + 1);
        let found = self.inner.find(name)?;
        if self.denied.as_ref() == Some(name) || self.at == Some(number) {
            self.cause
                .borrow_mut()
                .get_or_insert_with(|| format!("{name}: planted"));
            return None;
        }
        Some(found)
    }
    fn quot_initialized(&self) -> bool {
        self.inner.quot_initialized()
    }
    fn literal_facts(&self) -> &LiteralFacts {
        self.inner.literal_facts()
    }
    fn storage_failure(&self) -> Option<String> {
        self.cause.borrow().clone()
    }
    // As the library's environment: a name is known without its body.
    fn contains(&self, name: &Name) -> bool {
        self.inner.contains(name)
    }
}

type Made = Result<Vec<String>, KernelError>;
type Run = Box<dyn Fn(&dyn KernelEnv) -> Made>;

struct Case {
    name: &'static str,
    /// Whether the declaration is a correct one.
    correct: bool,
    run: Run,
}

fn checking(ci: ConstantInfo) -> Run {
    Box::new(move |env| check(env, ci.clone()).map(|c| shown(c.constants())))
}

fn adding(decl: InductiveDecl) -> Run {
    Box::new(move |env| add_inductive(env, &decl).map(|c| shown(c.constants())))
}

fn shown(cis: &[ConstantInfo]) -> Vec<String> {
    cis.iter().map(|c| format!("{c:?}")).collect()
}

/// `N : Type`, `z : N`, `un : N` unsafe, `Outer X := Inner X`, `Inner X := X`,
/// a container `L (A : Type) : Type` with `L.mk : A -> L A`, and `Eq`.
fn env() -> Environment {
    let mut env = Environment::new();
    let id_type = || pi("X", type0(), type0());
    for ci in [
        axiom("N", type0(), false),
        axiom("z", cnst("N"), false),
        axiom("un", cnst("N"), true),
        definition("Inner", id_type(), lam("X", type0(), Expr::BVar(0))),
        definition(
            "Outer",
            id_type(),
            lam("X", type0(), app(cnst("Inner"), Expr::BVar(0))),
        ),
    ] {
        env.add_constant(ci).unwrap_or_else(|e| panic!("{e}"));
    }
    let container = block(
        "L",
        1,
        id_type(),
        pi(
            "A",
            type0(),
            pi("a", Expr::BVar(0), app(cnst("L"), Expr::BVar(1))),
        ),
        false,
    );
    let u = Level::param(n("u"));
    let sort_u = Expr::Sort(u.clone());
    let eq =
        |a: Expr, b: Expr, c: Expr| app(app(app(Expr::Const(n("Eq"), vec![u.clone()]), a), b), c);
    let implicit = |name: &str, dom: Expr, cod: Expr| {
        Expr::Pi(
            BinderInfo::Implicit,
            n(name),
            Node::new(dom),
            Node::new(cod),
        )
    };
    let equality = InductiveDecl {
        lparams: vec![n("u")],
        nparams: 2,
        types: vec![InductiveType {
            name: n("Eq"),
            ty: implicit(
                "α",
                sort_u.clone(),
                pi(
                    "a",
                    Expr::BVar(0),
                    pi("b", Expr::BVar(1), Expr::Sort(Level::zero())),
                ),
            ),
            ctors: vec![Constructor {
                name: n("Eq.refl"),
                ty: implicit(
                    "α",
                    sort_u,
                    pi(
                        "a",
                        Expr::BVar(0),
                        eq(Expr::BVar(1), Expr::BVar(0), Expr::BVar(0)),
                    ),
                ),
            }],
        }],
        is_unsafe: false,
    };
    for decl in [container, equality] {
        let made = add_inductive(&env, &decl).unwrap_or_else(|e| panic!("{e:?}"));
        for ci in made.into_constants() {
            env.add_constant(ci).unwrap_or_else(|e| panic!("{e}"));
        }
    }
    env
}

fn cases() -> Vec<Case> {
    let outer = |t: Expr| app(cnst("Outer"), t);
    let one_field =
        |field: Expr, is_unsafe| block("I", 0, type0(), pi("x", field, cnst("I")), is_unsafe);
    vec![
        Case {
            name: "an unsafe block with a recursive field behind Outer",
            correct: true,
            run: adding(one_field(outer(cnst("I")), true)),
        },
        Case {
            name: "a safe block with a recursive field behind Outer",
            correct: true,
            run: adding(one_field(outer(cnst("I")), false)),
        },
        Case {
            name: "a nested block",
            correct: true,
            run: adding(one_field(app(cnst("L"), cnst("I")), false)),
        },
        // An unsafe one: no test of the safety of names stands behind it.
        Case {
            name: "an unsafe nested block",
            correct: true,
            run: adding(one_field(app(cnst("L"), cnst("I")), true)),
        },
        Case {
            name: "a safe definition over an unsafe axiom",
            correct: false,
            run: checking(definition("d", cnst("N"), cnst("un"))),
        },
        Case {
            name: "a safe block over an unsafe axiom",
            correct: false,
            run: adding(one_field(
                app(lam("_", cnst("N"), cnst("N")), cnst("un")),
                false,
            )),
        },
        Case {
            name: "a definition whose type is compared through Outer",
            correct: true,
            run: checking(definition("d", outer(cnst("N")), cnst("z"))),
        },
        Case {
            name: "an axiom",
            correct: true,
            run: checking(axiom("a", cnst("N"), false)),
        },
        Case {
            name: "the quotient primitives",
            correct: true,
            run: Box::new(|env| quot_constants(env).map(|c| shown(c.constants()))),
        },
    ]
}

/// Every lookup of every case fails once, and every constant fails for good:
/// nothing is accepted with a storage failure present, and where none was met
/// the answer is that of the whole environment.
#[test]
fn nothing_is_accepted_after_a_storage_failure() {
    fuel::set_budget(None);
    let env = env();
    let names: Vec<Name> = [
        "N", "z", "un", "Inner", "Outer", "L", "L.mk", "L.rec", "Eq", "Eq.refl", "Eq.rec",
    ]
    .into_iter()
    .map(n)
    .collect();
    let mut faults = Vec::new();
    for case in cases() {
        let healthy = Failing::new(&env, None, None);
        let whole = (case.run)(&healthy);
        assert_eq!(whole.is_ok(), case.correct, "{}: {whole:?}", case.name);
        let whole = whole.ok();
        let once = (0..healthy.asked.get()).map(|k| (None, Some(k)));
        let always = names.iter().map(|m| (Some(m.clone()), None));
        let mut met = 0;
        for (denied, at) in once.chain(always) {
            let failing = Failing::new(&env, denied, at);
            let got = (case.run)(&failing);
            match (failing.storage_failure(), got) {
                (None, got) => assert_eq!(got.ok(), whole, "{}: no failure met", case.name),
                (Some(_), Err(_)) => met += 1,
                (Some(cause), Ok(made)) => {
                    let how = if whole.as_ref() == Some(&made) {
                        "as with the constant"
                    } else {
                        "OTHERWISE than with the constant"
                    };
                    faults.push(format!(
                        "{}: accepted {how} ({cause}, lookup {at:?})",
                        case.name
                    ));
                }
            }
        }
        assert!(
            met > 0 || !faults.is_empty(),
            "{}: no lookup failed",
            case.name
        );
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A failure an earlier declaration met counts for the ones after it: the
/// environment is not whole any more, whatever they ask of it.
#[test]
fn a_failure_met_earlier_refuses_the_next_declaration() {
    fuel::set_budget(None);
    let env = env();
    for case in cases().into_iter().filter(|c| c.correct) {
        let failing = Failing::new(&env, None, Some(0));
        assert!(failing.find(&n("L")).is_none());
        let refused = (case.run)(&failing);
        match refused {
            Err(KernelError::Other(msg)) => {
                assert!(msg.contains("storage failure"), "{}: {msg}", case.name);
            }
            other => panic!("{}: {other:?}", case.name),
        }
    }
}

/// The question "does a safe declaration use an unsafe constant" answers for
/// itself: a name that could not be looked up is not a safe one. A name the
/// environment does not declare is left to the type checker, as before.
#[test]
fn an_unreadable_constant_is_not_a_safe_one() {
    let env = env();
    let judge = |env: &dyn KernelEnv, name: &str| {
        check_reference_safety(env, &n("d"), DefinitionSafety::Safe, &[&cnst(name)])
    };
    assert!(judge(&env, "z").is_ok());
    assert!(judge(&env, "un").is_err());
    assert!(judge(&env, "missing").is_ok());
    let failing = Failing::new(&env, Some(n("un")), None);
    match judge(&failing, "un") {
        Err(KernelError::Other(msg)) => assert!(msg.contains("storage failure"), "{msg}"),
        other => panic!("{other:?}"),
    }
}
