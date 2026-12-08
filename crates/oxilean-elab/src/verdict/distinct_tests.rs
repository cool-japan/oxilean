//! The table of pairs of `certainly_distinct` (step 3 of the design, test a), the guards of
//! `certify_distinct` and `print_user`.

use super::distinct::{
    certainly_distinct, certify_distinct, print_user, DistinctEvidence, MismatchPlace,
};
use crate::unify::MVAR_OFFSET;
use oxilean_kernel::{
    BinderInfo, Declaration, Environment, Expr, FVarId, Level, Literal, LocalDecl, Name, Node,
    ReducibilityHint, TypeChecker,
};

fn c(name: &str) -> Expr {
    Expr::Const(Name::str(name), vec![])
}
fn app(f: Expr, a: Expr) -> Expr {
    Expr::App(Node::new(f), Node::new(a))
}
fn app2(f: Expr, a: Expr, b: Expr) -> Expr {
    app(app(f, a), b)
}
fn arrow(a: Expr, b: Expr) -> Expr {
    Expr::Pi(
        BinderInfo::Default,
        Name::str("_"),
        Node::new(a),
        Node::new(b),
    )
}
fn prop() -> Expr {
    Expr::Sort(Level::zero())
}
fn ty1() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}
fn nat() -> Expr {
    c("Nat")
}
fn eq(a: Expr, b: Expr) -> Expr {
    let eq = Expr::Const(Name::str("Eq"), vec![Level::succ(Level::zero())]);
    app2(app(eq, nat()), a, b)
}
fn v(id: u64) -> Expr {
    Expr::FVar(FVarId(id))
}

// The locals of the table.
const P: u64 = 1;
const Q: u64 = 2;
const PRED: u64 = 3;
const A: u64 = 4;
const B: u64 = 5;
const HP: u64 = 6;
const HQ: u64 = 7;
const N: u64 = 8;
const META_PROP: u64 = MVAR_OFFSET + 1;
const META_NAT: u64 = MVAR_OFFSET + 2;

fn env() -> Environment {
    let mut env = match crate::frontend::prelude_environment() {
        Ok(env) => env,
        Err(e) => panic!("prelude: {e}"),
    };
    // `k : Nat → Nat := fun _ => 0`, a definition that reduces.
    let k = Declaration::Definition {
        name: Name::str("k_const_zero"),
        univ_params: vec![],
        ty: arrow(nat(), nat()),
        val: Expr::Lam(
            BinderInfo::Default,
            Name::str("x"),
            Node::new(nat()),
            Node::new(Expr::Lit(Literal::nat(0))),
        ),
        hint: ReducibilityHint::Regular(1),
    };
    if let Err(e) = env.add(k) {
        panic!("k_const_zero: {e:?}");
    }
    env
}

fn checker(env: &Environment) -> TypeChecker<'_> {
    let mut tc = TypeChecker::new(env);
    let locals: [(u64, &str, Expr); 10] = [
        (P, "p", prop()),
        (Q, "q", prop()),
        (PRED, "P", arrow(nat(), prop())),
        (A, "a", nat()),
        (B, "b", nat()),
        (HP, "hp", v(P)),
        (HQ, "hq", v(P)),
        (N, "n", nat()),
        (META_PROP, "?m", prop()),
        (META_NAT, "?n", nat()),
    ];
    for (id, name, ty) in locals {
        tc.push_local(LocalDecl {
            fvar: FVarId(id),
            name: Name::str(name),
            ty,
            val: None,
        });
    }
    tc
}

#[test]
fn pairs_that_are_certainly_distinct() {
    let env = env();
    let mut tc = checker(&env);
    let and = |x, y| app2(c("And"), x, y);
    let pairs: Vec<(&str, Expr, Expr)> = vec![
        ("p / q", v(P), v(Q)),
        ("P a / P b", app(v(PRED), v(A)), app(v(PRED), v(B))),
        ("a = b / a = a", eq(v(A), v(B)), eq(v(A), v(A))),
        ("p → q / q → p", arrow(v(P), v(Q)), arrow(v(Q), v(P))),
        (
            "0 / 1",
            Expr::Lit(Literal::nat(0)),
            Expr::Lit(Literal::nat(1)),
        ),
        ("Nat.succ ?n / a", app(c("Nat.succ"), v(META_NAT)), v(A)),
        ("p / p ∧ q", v(P), and(v(P), v(Q))),
        ("Prop / Type", prop(), ty1()),
    ];
    for (what, x, y) in pairs {
        assert!(
            certainly_distinct(&mut tc, &x, &y),
            "{what} must be certainly distinct"
        );
        assert!(certainly_distinct(&mut tc, &y, &x), "{what} (swapped)");
    }
}

#[test]
fn pairs_that_are_not_certainly_distinct() {
    let env = env();
    let mut tc = checker(&env);
    let not_p = app(c("Not"), v(P));
    let add_one = app2(c("Nat.add"), v(N), Expr::Lit(Literal::nat(1)));
    let u = Expr::Sort(Level::param(Name::str("u")));
    let w = Expr::Sort(Level::param(Name::str("v")));
    let pairs: Vec<(&str, Expr, Expr)> = vec![
        ("p / ?m", v(P), v(META_PROP)),
        ("two proofs of p", v(HP), v(HQ)),
        ("¬p / p → False", not_p, arrow(v(P), c("False"))),
        (
            "k a / k b, k a definition",
            app(c("k_const_zero"), v(A)),
            app(c("k_const_zero"), v(B)),
        ),
        (
            "Nat.add n 1 / Nat.succ n",
            add_one,
            app(c("Nat.succ"), v(N)),
        ),
        ("Sort u / Sort v", u, w),
        ("a / a", v(A), v(A)),
        ("?n / a", v(META_NAT), v(A)),
    ];
    for (what, x, y) in pairs {
        assert!(
            !certainly_distinct(&mut tc, &x, &y),
            "{what} must not be certainly distinct"
        );
        assert!(!certainly_distinct(&mut tc, &y, &x), "{what} (swapped)");
    }
}

#[test]
fn a_structure_and_its_eta_expansion_are_not_distinct() {
    let env = env();
    let mut tc = checker(&env);
    // `x : Prod Nat Nat` against `⟨x.1, x.2⟩`.
    let prod = app2(
        Expr::Const(Name::str("Prod"), vec![Level::zero(), Level::zero()]),
        nat(),
        nat(),
    );
    let x = FVarId(40);
    tc.push_local(LocalDecl {
        fvar: x,
        name: Name::str("x"),
        ty: prod,
        val: None,
    });
    let proj = |i| Expr::Proj(Name::str("Prod"), i, Node::new(v(40)));
    let mk = app2(
        app2(
            Expr::Const(Name::str("Prod.mk"), vec![Level::zero(), Level::zero()]),
            nat(),
            nat(),
        ),
        proj(0),
        proj(1),
    );
    assert!(!certainly_distinct(&mut tc, &v(40), &mk));
}

#[test]
fn the_guards_of_certify_distinct() {
    let good = DistinctEvidence {
        distinct: true,
        faithful: true,
        propositions: true,
        verified: true,
        printable: true,
    };
    assert!(certify_distinct(MismatchPlace::Expected, good).is_ok());
    for bad in [
        DistinctEvidence {
            distinct: false,
            ..good
        },
        DistinctEvidence {
            verified: false,
            ..good
        },
        DistinctEvidence {
            faithful: false,
            ..good
        },
        DistinctEvidence {
            printable: false,
            ..good
        },
        DistinctEvidence {
            propositions: false,
            ..good
        },
    ] {
        assert!(
            certify_distinct(MismatchPlace::Expected, bad).is_err(),
            "{bad:?}"
        );
    }
    // Where Lean only unifies, types that are not propositions may be certain.
    let not_props = DistinctEvidence {
        propositions: false,
        ..good
    };
    assert!(certify_distinct(MismatchPlace::Unify, not_props).is_ok());
}

#[test]
fn print_user_refuses_the_printer_s_fallbacks() {
    assert_eq!(print_user("p ∧ q".into()).as_deref(), Some("p ∧ q"));
    assert_eq!(print_user("?a = b".into()).as_deref(), Some("?a = b"));
    for bad in ["#0 = a", "_fvar.12", "?m.3 = ?m.3"] {
        assert!(print_user(bad.into()).is_none(), "{bad}");
    }
}
