//! Gate G11-SHAPES of wave E1 (decision G11 of `e1-kernel-design`): the
//! constants the kernel's port of Lean's `add_inductive`
//! (`src/kernel/inductive.cpp:1223-1340`) and `add_quot`
//! (`src/kernel/quot.cpp:47-108`) make for small declarations, held to the
//! terms Lean's kernel makes for them, written out by hand from the C++
//! source: binder names (`motive`, the constructor's last component for a
//! minor premise, `t` for the major premise, `<field>_ih` for an induction
//! hypothesis, `a` for an arrow), binder infos (`infer_implicit(rec_ty, true)`,
//! `inductive.cpp:798`), the elimination level (`u`, or `u_<i>` when the
//! declaration has a `u`, `:567-579`), the `k` flag and `is_prop`
//! (`normalizes_to_zero` of the result level, reached through `whnf`).
//!
//! Every comparison is `==` (Lean's `Expr.equal`: binder names and infos
//! included). The whole of `Init` (616 recursors, 4 quotient primitives) is
//! held to Lean's records by `oxilean-export`'s `g11_terms` gate; this file
//! keeps the shapes in the kernel's own tests.

use oxilean_kernel::env::quot_lean::add_quot_lean;
use oxilean_kernel::inductive::lean::{add_inductive, Constructor, InductiveDecl, InductiveType};
use oxilean_kernel::{
    BinderInfo, ConstantInfo, ConstantVal, DefinitionSafety, DefinitionVal, Environment, Expr,
    KernelEnvMut, Level, Name, Node, ReducibilityHint,
};

fn n(s: &str) -> Name {
    Name::from_str(s)
}
fn c(s: &str, ls: Vec<Level>) -> Expr {
    Expr::Const(n(s), ls)
}
fn app(f: Expr, args: &[Expr]) -> Expr {
    args.iter()
        .fold(f, |acc, a| Expr::App(Node::new(acc), Node::new(a.clone())))
}
fn pi(bi: BinderInfo, name: &str, d: Expr, b: Expr) -> Expr {
    Expr::Pi(bi, n(name), Node::new(d), Node::new(b))
}
fn lam(name: &str, d: Expr, b: Expr) -> Expr {
    Expr::Lam(BinderInfo::Default, n(name), Node::new(d), Node::new(b))
}
fn bv(i: u32) -> Expr {
    Expr::BVar(i)
}
fn u() -> Level {
    Level::param(n("u"))
}
fn sort(l: Level) -> Expr {
    Expr::Sort(l)
}
fn type0() -> Expr {
    sort(Level::succ(Level::zero()))
}
use BinderInfo::{Default as D, Implicit as I};

/// Add the block to `env` through the port and return what it made.
fn add(env: &mut Environment, decl: &InductiveDecl) -> Vec<ConstantInfo> {
    let checked = add_inductive(&*env, decl).unwrap_or_else(|e| panic!("add_inductive: {e:?}"));
    let made = checked.constants().to_vec();
    env.add_checked(checked)
        .unwrap_or_else(|e| panic!("add_checked: {e:?}"));
    made
}

fn simple(
    name: &str,
    ty: Expr,
    lparams: &[&str],
    nparams: u64,
    ctors: &[(&str, Expr)],
) -> InductiveDecl {
    InductiveDecl {
        lparams: lparams.iter().map(|s| n(s)).collect(),
        nparams,
        types: vec![InductiveType {
            name: n(name),
            ty,
            ctors: ctors
                .iter()
                .map(|(cn, t)| Constructor {
                    name: n(cn),
                    ty: t.clone(),
                })
                .collect(),
        }],
        is_unsafe: false,
    }
}

fn rec<'a>(env: &'a Environment, name: &str) -> &'a oxilean_kernel::RecursorVal {
    env.get_recursor_val(&n(name))
        .unwrap_or_else(|| panic!("{name} is not a recursor"))
}

fn is_prop(env: &Environment, name: &str) -> bool {
    match env.find(&n(name)) {
        Some(ConstantInfo::Inductive(v)) => v.is_prop,
        other => panic!("{name}: {other:?}"),
    }
}

#[test]
fn bool_rec_is_leans() {
    let mut env = Environment::new();
    let bool_c = c("Bool", vec![]);
    add(
        &mut env,
        &simple(
            "Bool",
            type0(),
            &[],
            0,
            &[
                ("Bool.false", bool_c.clone()),
                ("Bool.true", bool_c.clone()),
            ],
        ),
    );
    // Bool.rec.{u} : {motive : (t : Bool) → Sort u} → (false : motive Bool.false)
    //   → (true : motive Bool.true) → (t : Bool) → motive t
    let motive_ty = pi(D, "t", bool_c.clone(), sort(u()));
    let ty = pi(
        I,
        "motive",
        motive_ty.clone(),
        pi(
            D,
            "false",
            app(bv(0), &[c("Bool.false", vec![])]),
            pi(
                D,
                "true",
                app(bv(1), &[c("Bool.true", vec![])]),
                pi(D, "t", bool_c, app(bv(3), &[bv(0)])),
            ),
        ),
    );
    let r = rec(&env, "Bool.rec");
    assert_eq!(r.common.level_params, vec![n("u")]);
    assert_eq!(r.common.ty, ty);
    assert_eq!(
        (r.num_params, r.num_indices, r.num_motives, r.num_minors),
        (0, 0, 1, 2)
    );
    assert!(!r.k);
    // Rule `Bool.false`: fun motive false true => false
    let rhs = lam(
        "motive",
        motive_ty.clone(),
        lam(
            "false",
            app(bv(0), &[c("Bool.false", vec![])]),
            lam("true", app(bv(1), &[c("Bool.true", vec![])]), bv(1)),
        ),
    );
    assert_eq!(r.rules[0].ctor, n("Bool.false"));
    assert_eq!(r.rules[0].nfields, 0);
    assert_eq!(r.rules[0].rhs, rhs);
    assert!(!is_prop(&env, "Bool"));
}

#[test]
fn nat_rec_is_leans() {
    let mut env = Environment::new();
    let nat = c("Nat", vec![]);
    add(
        &mut env,
        &simple(
            "Nat",
            type0(),
            &[],
            0,
            &[
                ("Nat.zero", nat.clone()),
                ("Nat.succ", pi(D, "n", nat.clone(), nat.clone())),
            ],
        ),
    );
    let motive_ty = pi(D, "t", nat.clone(), sort(u()));
    // succ : (n : Nat) → (n_ih : motive n) → motive (Nat.succ n)
    let succ_minor = |motive: u32| {
        pi(
            D,
            "n",
            nat.clone(),
            pi(
                D,
                "n_ih",
                app(bv(motive + 1), &[bv(0)]),
                app(bv(motive + 2), &[app(c("Nat.succ", vec![]), &[bv(1)])]),
            ),
        )
    };
    let ty = pi(
        I,
        "motive",
        motive_ty.clone(),
        pi(
            D,
            "zero",
            app(bv(0), &[c("Nat.zero", vec![])]),
            pi(
                D,
                "succ",
                succ_minor(1),
                pi(D, "t", nat.clone(), app(bv(3), &[bv(0)])),
            ),
        ),
    );
    let r = rec(&env, "Nat.rec");
    assert_eq!(r.common.ty, ty);
    // Rule `Nat.succ`: fun motive zero succ n => succ n (Nat.rec.{u} motive zero succ n)
    let rhs = lam(
        "motive",
        motive_ty,
        lam(
            "zero",
            app(bv(0), &[c("Nat.zero", vec![])]),
            lam(
                "succ",
                succ_minor(1),
                lam(
                    "n",
                    nat,
                    app(
                        bv(1),
                        &[
                            bv(0),
                            app(c("Nat.rec", vec![u()]), &[bv(3), bv(2), bv(1), bv(0)]),
                        ],
                    ),
                ),
            ),
        ),
    );
    assert_eq!(r.rules[1].ctor, n("Nat.succ"));
    assert_eq!(r.rules[1].nfields, 1);
    assert_eq!(r.rules[1].rhs, rhs);
}

/// `inductive Eq.{u_1} {α : Sort u_1} (a : α) : α → Prop | refl : Eq a a`
/// (two parameters, one index) over `env`.
fn add_eq(env: &mut Environment) {
    let u1 = Level::param(n("u_1"));
    let eq_ty = pi(
        I,
        "α",
        sort(u1.clone()),
        pi(D, "a", bv(0), pi(D, "b", bv(1), sort(Level::zero()))),
    );
    let refl_ty = pi(
        I,
        "α",
        sort(u1.clone()),
        pi(
            D,
            "a",
            bv(0),
            app(c("Eq", vec![u1]), &[bv(1), bv(0), bv(0)]),
        ),
    );
    add(
        env,
        &simple("Eq", eq_ty, &["u_1"], 2, &[("Eq.refl", refl_ty)]),
    );
}

#[test]
fn eq_rec_is_leans_with_k() {
    let mut env = Environment::new();
    add_eq(&mut env);
    let u1 = Level::param(n("u_1"));
    let eq = |a: Expr, x: Expr, y: Expr| app(c("Eq", vec![u1.clone()]), &[a, x, y]);
    // Eq.rec.{u, u_1} : {α : Sort u_1} → {a : α} → {motive : (b : α) → a = b → Sort u}
    //   → (refl : motive a (Eq.refl a)) → {b : α} → (t : a = b) → motive b t
    let ty = pi(
        I,
        "α",
        sort(u1.clone()),
        pi(
            I,
            "a",
            bv(0),
            pi(
                I,
                "motive",
                pi(
                    D,
                    "b",
                    bv(1),
                    pi(D, "t", eq(bv(2), bv(1), bv(0)), sort(u())),
                ),
                pi(
                    D,
                    "refl",
                    app(
                        bv(0),
                        &[bv(1), app(c("Eq.refl", vec![u1.clone()]), &[bv(2), bv(1)])],
                    ),
                    pi(
                        I,
                        "b",
                        bv(3),
                        pi(D, "t", eq(bv(4), bv(3), bv(0)), app(bv(3), &[bv(1), bv(0)])),
                    ),
                ),
            ),
        ),
    );
    let r = rec(&env, "Eq.rec");
    assert_eq!(r.common.level_params, vec![n("u"), n("u_1")]);
    assert_eq!(r.common.ty, ty);
    assert_eq!(
        (r.num_params, r.num_indices, r.num_motives, r.num_minors),
        (2, 1, 1, 1)
    );
    assert!(r.k, "Eq is a K-like target");
    assert!(is_prop(&env, "Eq"));
}

#[test]
fn the_elimination_level_avoids_the_declarations_u() {
    // `inductive Box.{u} (α : Sort u) : Sort (max 1 u) | mk : α → Box α`: the
    // elimination level is `u_1` (`inductive.cpp:567-579`).
    let mut env = Environment::new();
    let box_ty = pi(
        D,
        "α",
        sort(u()),
        sort(Level::max(Level::succ(Level::zero()), u())),
    );
    let mk_ty = pi(
        D,
        "α",
        sort(u()),
        pi(D, "x", bv(0), app(c("Box", vec![u()]), &[bv(1)])),
    );
    add(
        &mut env,
        &simple("Box", box_ty, &["u"], 1, &[("Box.mk", mk_ty)]),
    );
    let r = rec(&env, "Box.rec");
    assert_eq!(r.common.level_params, vec![n("u_1"), n("u")]);
    assert!(!is_prop(&env, "Box"));
}

#[test]
fn is_prop_is_the_result_level_after_whnf() {
    // `def MyProp : Type := Prop` and `inductive P : MyProp | mk : P`: the
    // type reaches its sort only through `whnf` (`inductive.cpp:262-283`),
    // and `normalizes_to_zero` of that level is Lean's `isProp`; a type in
    // `Sort (imax u 0)` is a proposition too (`level.cpp:163-175`).
    let mut env = Environment::new();
    let my_prop = ConstantInfo::Definition(DefinitionVal {
        common: ConstantVal {
            name: n("MyProp"),
            level_params: vec![],
            ty: type0(),
        },
        value: sort(Level::zero()),
        hints: ReducibilityHint::Abbrev,
        safety: DefinitionSafety::Safe,
        all: vec![n("MyProp")],
    });
    let checked = oxilean_kernel::check::check(&env, my_prop).unwrap_or_else(|e| panic!("{e:?}"));
    env.add_checked(checked).unwrap_or_else(|e| panic!("{e:?}"));
    add(
        &mut env,
        &simple(
            "P",
            c("MyProp", vec![]),
            &[],
            0,
            &[("P.mk", c("P", vec![]))],
        ),
    );
    assert!(is_prop(&env, "P"));
    let imax = sort(Level::imax(u(), Level::zero()));
    add(&mut env, &simple("Q", imax, &["u"], 0, &[]));
    assert!(is_prop(&env, "Q"));
    add(&mut env, &simple("R", type0(), &[], 0, &[]));
    assert!(!is_prop(&env, "R"));
}

#[test]
fn quot_primitives_are_leans() {
    let mut env = Environment::new();
    add_eq(&mut env);
    add_quot_lean(&mut env).unwrap_or_else(|e| panic!("add_quot: {e:?}"));
    assert!(env.quot_initialized());
    let rel = |alpha: u32| {
        pi(
            D,
            "a",
            bv(alpha),
            pi(D, "a", bv(alpha + 1), sort(Level::zero())),
        )
    };
    // Quot.{u} : {α : Sort u} → (r : α → α → Prop) → Sort u
    let quot_ty = pi(I, "α", sort(u()), pi(D, "r", rel(0), sort(u())));
    assert_eq!(
        env.find(&n("Quot")).map(|ci| ci.ty().clone()),
        Some(quot_ty)
    );
    // Quot.mk.{u} : {α : Sort u} → (r : α → α → Prop) → (a : α) → @Quot α r
    let mk_ty = pi(
        I,
        "α",
        sort(u()),
        pi(
            D,
            "r",
            rel(0),
            pi(D, "a", bv(1), app(c("Quot", vec![u()]), &[bv(2), bv(1)])),
        ),
    );
    assert_eq!(
        env.find(&n("Quot.mk")).map(|ci| ci.ty().clone()),
        Some(mk_ty)
    );
    for name in ["Quot.lift", "Quot.ind"] {
        let ci = env.find(&n(name)).unwrap_or_else(|| panic!("{name}"));
        assert!(matches!(ci, ConstantInfo::Quotient(_)), "{name}");
    }
    assert_eq!(
        env.find(&n("Quot.lift"))
            .map(|ci| ci.level_params().to_vec()),
        Some(vec![n("u"), n("v")])
    );
}
