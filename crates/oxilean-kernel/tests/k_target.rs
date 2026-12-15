//! The `k` flag of the recursors the kernel's port of Lean's `add_inductive`
//! makes (`inductive::lean`), held to Lean's `init_K_target`
//! (`src/kernel/inductive.cpp:582-604`, Lean v4.37.0-rc1): a declaration is a
//! target for K-like reduction when it is not mutual, its result is a
//! proposition (`normalizes_to_zero` of the result level), it has exactly one
//! constructor, and that constructor has no field after the parameters.
//!
//! The case that only the replay of all of `Init` guarded before: a
//! one-field `Prop` structure is NOT a K target (`Nonempty` is one; its record
//! says `k = false`). A port that counted the first field as a parameter
//! would call it one, and the kernel would then reduce `W.rec` on any proof of
//! `W p` as if it were `W.mk`, which Lean's kernel does not.

use oxilean_kernel::inductive::lean::{add_inductive, Constructor, InductiveDecl, InductiveType};
use oxilean_kernel::{BinderInfo, Environment, Expr, KernelEnvMut, Level, Name, Node};

fn n(s: &str) -> Name {
    Name::from_str(s)
}
fn c(s: &str) -> Expr {
    Expr::Const(n(s), vec![])
}
fn app(f: Expr, a: Expr) -> Expr {
    Expr::App(Node::new(f), Node::new(a))
}
fn pi(name: &str, d: Expr, b: Expr) -> Expr {
    Expr::Pi(BinderInfo::Default, n(name), Node::new(d), Node::new(b))
}
fn prop() -> Expr {
    Expr::Sort(Level::zero())
}
fn type0() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

/// Add a one-type, one-constructor block through the port; return the `k`
/// flag of its recursor `<name>.rec`.
fn k_of(name: &str, nparams: u64, ty: Expr, ctor: &str, ctor_ty: Expr) -> bool {
    let decl = InductiveDecl {
        lparams: vec![],
        nparams,
        types: vec![InductiveType {
            name: n(name),
            ty,
            ctors: vec![Constructor {
                name: n(ctor),
                ty: ctor_ty,
            }],
        }],
        is_unsafe: false,
    };
    let mut env = Environment::new();
    let checked = add_inductive(&env, &decl).unwrap_or_else(|e| panic!("add_inductive: {e:?}"));
    env.add_checked(checked)
        .unwrap_or_else(|e| panic!("add_checked: {e:?}"));
    let rec_name = format!("{name}.rec");
    env.get_recursor_val(&n(&rec_name))
        .unwrap_or_else(|| panic!("{rec_name} is not a recursor"))
        .k
}

#[test]
fn a_one_field_prop_structure_is_not_a_k_target() {
    // inductive W (p : Prop) : Prop | mk : (h : p) → W p
    let k = k_of(
        "W",
        1,
        pi("p", prop(), prop()),
        "W.mk",
        pi(
            "p",
            prop(),
            pi("h", Expr::BVar(0), app(c("W"), Expr::BVar(1))),
        ),
    );
    assert!(
        !k,
        "Lean's init_K_target: one field after the parameters, k = false"
    );
}

#[test]
fn a_one_field_prop_structure_without_parameters_is_not_a_k_target() {
    // inductive V : Prop | mk : (h : True') → V, over `inductive True' : Prop | intro`
    let mut env = Environment::new();
    let truth = InductiveDecl {
        lparams: vec![],
        nparams: 0,
        types: vec![InductiveType {
            name: n("True'"),
            ty: prop(),
            ctors: vec![Constructor {
                name: n("True'.intro"),
                ty: c("True'"),
            }],
        }],
        is_unsafe: false,
    };
    let checked = add_inductive(&env, &truth).unwrap_or_else(|e| panic!("add_inductive: {e:?}"));
    env.add_checked(checked)
        .unwrap_or_else(|e| panic!("add_checked: {e:?}"));
    let v = InductiveDecl {
        lparams: vec![],
        nparams: 0,
        types: vec![InductiveType {
            name: n("V"),
            ty: prop(),
            ctors: vec![Constructor {
                name: n("V.mk"),
                ty: pi("h", c("True'"), c("V")),
            }],
        }],
        is_unsafe: false,
    };
    let checked = add_inductive(&env, &v).unwrap_or_else(|e| panic!("add_inductive: {e:?}"));
    env.add_checked(checked)
        .unwrap_or_else(|e| panic!("add_checked: {e:?}"));
    assert!(env.get_recursor_val(&n("True'.rec")).is_some_and(|r| r.k));
    assert!(env.get_recursor_val(&n("V.rec")).is_some_and(|r| !r.k));
}

#[test]
fn a_prop_with_one_constructor_and_no_field_is_a_k_target() {
    // inductive T : Prop | intro : T
    assert!(k_of("T", 0, prop(), "T.intro", c("T")));
    // inductive P (p : Prop) : Prop | mk : P p   (a parameter, no field)
    assert!(k_of(
        "P",
        1,
        pi("p", prop(), prop()),
        "P.mk",
        pi("p", prop(), app(c("P"), Expr::BVar(0))),
    ));
}

#[test]
fn a_type_with_one_constructor_and_no_field_is_not_a_k_target() {
    // inductive U : Type | unit : U   (not a proposition)
    assert!(!k_of("U", 0, type0(), "U.unit", c("U")));
}
