//! What the nested stage puts back is type-checked.
//!
//! A nested family (`T | mk : C T b → T`) is derived over a copy of its
//! container `C`, in which the container's parameters are filled in and gone.
//! An argument the container never uses (`b` here) leaves no trace in that
//! copy, so checking the copy says nothing about it; then the constructor
//! types, the recursors and their rules are written back over `C T b`. Lean's
//! kernel type-checks each application `C T b` and every term it has written
//! back (`environment::add_inductive`), and refuses an argument that holds a
//! local variable (`is_nested_inductive_app`).
//!
//! Held here, for ill-formed arguments of several kinds and for every public
//! way to a nested family: it is refused and leaves nothing in the
//! environment; and the well-formed ones are accepted, with nothing in the
//! environment afterwards but the family.
//!
//! The ill-formed families are made from well-formed ones: a marker (the
//! constant `b0`, or `w0`) stands in the argument, and is replaced throughout
//! — which is what the derivation of the ill-formed declaration writes.

use oxilean_kernel::declaration::{AxiomVal, ConstantInfo, ConstantVal, RecursorVal};
use oxilean_kernel::expr_util::replace_expr;
use oxilean_kernel::inductive::specialize_nested;
use oxilean_kernel::{
    add_derived_family, check_and_derive_family, check_and_derive_family_nested, fuel,
    restore_nested, verify_nested_bundle, BinderInfo, Environment, Expr, InductiveSpec,
    KernelError, Level, Name, Node,
};

fn n(s: &str) -> Name {
    Name::from_str(s)
}

fn cnst(s: &str) -> Expr {
    Expr::Const(n(s), vec![])
}

fn app(f: Expr, args: &[Expr]) -> Expr {
    args.iter()
        .fold(f, |f, a| Expr::App(Node::new(f), Node::new(a.clone())))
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

fn axiom(name: &str, lparams: &[&str], ty: Expr) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: ConstantVal {
            name: n(name),
            level_params: lparams.iter().map(|p| n(p)).collect(),
            ty,
        },
        is_unsafe: false,
    })
}

/// `B : Type`, `b0 : B`, `c.{v} : B`, `R : B → Type`, and three containers:
///
/// * `Phantom (A : Type) (b : B) : Type | mk : Phantom A b`, which uses
///   neither parameter;
/// * `Uses (A : Type) (b : B) : Type | mk : A → R b → Uses A b`;
/// * `L (A : Type) : Type | nil | cons : A → L A → L A`;
///
/// and a structure `C : Type | mk : B → C`.
fn base() -> Environment {
    let bv = Expr::BVar;
    let mut env = Environment::new();
    for ci in [
        axiom("B", &[], type0()),
        axiom("b0", &[], cnst("B")),
        axiom("w0", &[], cnst("B")),
        axiom("c", &["v"], cnst("B")),
        axiom("R", &[], pi("b", cnst("B"), type0())),
    ] {
        env.add_constant(ci).unwrap_or_else(|e| panic!("{e}"));
    }
    let two = |inner: Expr| pi("A", type0(), pi("b", cnst("B"), inner));
    let l = |a: Expr| app(cnst("L"), &[a]);
    let containers = [
        (
            2,
            InductiveSpec::new(
                n("Phantom"),
                two(type0()),
                vec![(n("Phantom.mk"), two(app(cnst("Phantom"), &[bv(1), bv(0)])))],
            ),
        ),
        (
            2,
            InductiveSpec::new(
                n("Uses"),
                two(type0()),
                vec![(
                    n("Uses.mk"),
                    two(pi(
                        "a",
                        bv(1),
                        pi(
                            "r",
                            app(cnst("R"), &[bv(1)]),
                            app(cnst("Uses"), &[bv(3), bv(2)]),
                        ),
                    )),
                )],
            ),
        ),
        (
            1,
            InductiveSpec::new(
                n("L"),
                pi("A", type0(), type0()),
                vec![
                    (n("L.nil"), pi("A", type0(), l(bv(0)))),
                    (
                        n("L.cons"),
                        pi("A", type0(), pi("h", bv(0), pi("t", l(bv(1)), l(bv(2))))),
                    ),
                ],
            ),
        ),
    ];
    let structure = InductiveSpec::new(
        n("C"),
        type0(),
        vec![(n("C.mk"), pi("val", cnst("B"), cnst("C")))],
    );
    for (num_params, spec) in containers.into_iter().chain([(0, structure)]) {
        let name = spec.name.clone();
        let made = check_and_derive_family(&env, &[], num_params, &[spec])
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        for ci in made.into_constant_infos() {
            env.add_constant(ci).unwrap_or_else(|e| panic!("{e}"));
        }
    }
    env
}

/// `T : Type | mk : ctor_ty`.
fn t_spec(ctor_ty: Expr) -> Vec<InductiveSpec> {
    vec![InductiveSpec::new(
        n("T"),
        type0(),
        vec![(n("T.mk"), ctor_ty)],
    )]
}

fn phantom(a: Expr, b: Expr) -> Expr {
    app(cnst("Phantom"), &[a, b])
}

/// What stands in the place of which marker.
type Junk = Vec<(&'static str, Expr)>;

/// `e` with each term of `junk` in the place of its marker, as it stands: a
/// bound variable of the term is not moved.
fn forged(e: &Expr, junk: &[(&str, Expr)]) -> Expr {
    replace_expr(e, &mut |sub, _| match sub {
        Expr::Const(c, _) => junk
            .iter()
            .find(|(marker, _)| *c == n(marker))
            .map(|(_, term)| term.clone()),
        _ => None,
    })
}

/// The names in a family's terms by which the derivation calls its recursors,
/// replaced by the ones Lean's kernel gives them: `T.rec`, `T.rec_1`, ….
fn under_leans_names(mut family: Vec<ConstantInfo>) -> Vec<ConstantInfo> {
    let names: Vec<(Name, Name)> = family
        .iter()
        .filter(|ci| matches!(ci, ConstantInfo::Recursor(_)))
        .enumerate()
        .map(|(i, ci)| {
            let last = match i {
                0 => "rec".to_string(),
                i => format!("rec_{i}"),
            };
            (ci.name().clone(), Name::mk_str(n("T"), last))
        })
        .collect();
    let renamed = |e: &Expr| {
        replace_expr(e, &mut |sub, _| match sub {
            Expr::Const(c, levels) => names
                .iter()
                .find(|(from, _)| from == c)
                .map(|(_, to)| Expr::Const(to.clone(), levels.clone())),
            _ => None,
        })
    };
    let mut next = 0;
    for ci in &mut family {
        if let ConstantInfo::Recursor(r) = ci {
            r.common.name = names[next].1.clone();
            r.common.ty = renamed(&r.common.ty);
            for rule in &mut r.rules {
                rule.rhs = renamed(&rule.rhs);
            }
            next += 1;
        }
    }
    family
}

/// The family of the well-formed declaration `specs`, by the public steps of
/// the derivation, under Lean's names.
fn family_of(env: &Environment, specs: &[InductiveSpec]) -> Vec<ConstantInfo> {
    let (raw, expanded) =
        check_and_derive_family_nested(env, &[], 0, specs).unwrap_or_else(|e| panic!("{e:?}"));
    let expanded = expanded.unwrap_or_else(|| panic!("the family is nested"));
    under_leans_names(restore_nested(raw, &expanded).into_constant_infos())
}

/// The same family with `junk` in the place of the markers.
fn forged_family(family: &[ConstantInfo], junk: &[(&str, Expr)]) -> Vec<ConstantInfo> {
    let mut family = family.to_vec();
    for ci in &mut family {
        match ci {
            ConstantInfo::Constructor(c) => c.common.ty = forged(&c.common.ty, junk),
            ConstantInfo::Recursor(r) => {
                r.common.ty = forged(&r.common.ty, junk);
                for rule in &mut r.rules {
                    rule.rhs = forged(&rule.rhs, junk);
                }
            }
            _ => {}
        }
    }
    family
}

fn recursors(family: &[ConstantInfo]) -> Vec<RecursorVal> {
    family
        .iter()
        .filter_map(|ci| match ci {
            ConstantInfo::Recursor(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

/// The four public ways from a declaration to an installed nested family.
/// Each gives the environment it ends with, or the refusal. The family is
/// handed to the install under Lean's names: under the names of the
/// derivation it is refused for them (`inductive::installed`), whatever its
/// terms are.
fn ways(
    env: &Environment,
    specs: &[InductiveSpec],
    family: &[ConstantInfo],
) -> Vec<(&'static str, Environment, Result<(), KernelError>)> {
    let mut out = Vec::new();

    let mut work = env.clone();
    let done = check_and_derive_family_nested(&work, &[], 0, specs).and_then(|(raw, expanded)| {
        let expanded = expanded.unwrap_or_else(|| panic!("the family is nested"));
        let restored = restore_nested(raw, &expanded).into_constant_infos();
        add_derived_family(&mut work, under_leans_names(restored))
    });
    out.push(("derived, restored, added", work, done));

    let mut work = env.clone();
    let done = verify_nested_bundle(&work, &[], 0, specs, &recursors(family))
        .and_then(|made| add_derived_family(&mut work, made.into_constant_infos()));
    out.push(("verified against its records, added", work, done));

    let mut work = env.clone();
    let done = specialize_nested(&work, &[], 0, specs).and_then(|expanded| {
        let expanded = expanded.unwrap_or_else(|| panic!("the family is nested"));
        let raw = check_and_derive_family(&work, &[], 0, &expanded.specs)?;
        let restored = restore_nested(raw, &expanded).into_constant_infos();
        add_derived_family(&mut work, under_leans_names(restored))
    });
    out.push(("specialized, derived, restored, added", work, done));

    let mut work = env.clone();
    let done = add_derived_family(&mut work, family.to_vec());
    out.push(("handed over as constants, added", work, done));
    out
}

/// An ill-formed declaration of `T : ty`: the well-formed one of the
/// constructor type `well_formed`, and what stands in it for the markers.
struct IllFormed {
    what: &'static str,
    ty: Expr,
    well_formed: Expr,
    junk: Junk,
}

impl IllFormed {
    /// The well-formed declaration.
    fn neighbour(&self) -> Vec<InductiveSpec> {
        vec![InductiveSpec::new(
            n("T"),
            self.ty.clone(),
            vec![(n("T.mk"), self.well_formed.clone())],
        )]
    }
    /// The ill-formed one.
    fn specs(&self) -> Vec<InductiveSpec> {
        vec![InductiveSpec::new(
            n("T"),
            self.ty.clone(),
            vec![(n("T.mk"), forged(&self.well_formed, &self.junk))],
        )]
    }
    /// The constants the derivation of the ill-formed one writes.
    fn family(&self, env: &Environment) -> Vec<ConstantInfo> {
        forged_family(&family_of(env, &self.neighbour()), &self.junk)
    }
}

/// Ill-formed terms in an argument the container does not use.
fn ill_formed() -> Vec<IllFormed> {
    let t = || cnst("T");
    let b0 = || cnst("b0");
    let direct = || pi("x", phantom(t(), b0()), t());
    let case = |what, well_formed, junk: Expr| IllFormed {
        what,
        ty: type0(),
        well_formed,
        junk: vec![("b0", junk)],
    };
    vec![
        case(
            "a variable of an earlier field",
            pi("b", cnst("B"), pi("x", phantom(t(), b0()), t())),
            Expr::BVar(0),
        ),
        case(
            "a variable bound in the field",
            pi("f", pi("b", cnst("B"), phantom(t(), b0())), t()),
            Expr::BVar(0),
        ),
        case("a term of another type", direct(), t()),
        case(
            "an application of no function",
            direct(),
            app(cnst("c'"), &[cnst("c'")]),
        ),
        case(
            "a universe parameter the declaration does not have",
            direct(),
            Expr::Const(n("c"), vec![Level::param(n("w"))]),
        ),
        case(
            "a constant with too few universe levels",
            direct(),
            Expr::Const(n("c"), vec![]),
        ),
        case("a constant that is not declared", direct(), cnst("nowhere")),
        case(
            "a projection out of a term of another type",
            direct(),
            Expr::Proj(n("C"), 0, Node::new(cnst("c'"))),
        ),
        case(
            "a term of another type, one container further in",
            pi("x", phantom(phantom(t(), b0()), cnst("c'")), t()),
            t(),
        ),
        case(
            "a term of another type under a lambda",
            pi(
                "x",
                phantom(t(), app(lam("y", cnst("B"), b0()), &[cnst("c'")])),
                t(),
            ),
            t(),
        ),
        // `T : B → Type | mk : (w : B) → Phantom (T w) (C.0 (C.0 w)) → T w`:
        // `w` is no `C`, and both arguments hold the constructor's variable.
        IllFormed {
            what: "a projection out of the variable that is also the index",
            ty: pi("w", cnst("B"), type0()),
            well_formed: pi(
                "w",
                cnst("B"),
                pi(
                    "x",
                    phantom(app(t(), &[cnst("w0")]), b0()),
                    app(t(), &[Expr::BVar(1)]),
                ),
            ),
            junk: vec![
                ("w0", Expr::BVar(0)),
                (
                    "b0",
                    Expr::Proj(
                        n("C"),
                        0,
                        Node::new(Expr::Proj(n("C"), 0, Node::new(Expr::BVar(0)))),
                    ),
                ),
            ],
        },
    ]
}

/// [`base`] with `c' : B`, a second element of `B` that is no marker.
fn env() -> Environment {
    let mut env = base();
    env.add_constant(axiom("c'", &[], cnst("B")))
        .unwrap_or_else(|e| panic!("{e}"));
    env
}

fn names(env: &Environment) -> Vec<String> {
    let mut names: Vec<String> = env
        .constant_infos()
        .map(|(name, _)| name.to_string())
        .collect();
    names.sort();
    names
}

/// Every way to an ill-formed nested family ends in a refusal that is a
/// verdict (not "unsupported"), and in the environment it began with.
#[test]
fn an_ill_formed_argument_the_container_drops_is_refused_on_every_way() {
    let env = env();
    let before = names(&env);
    let mut faults = Vec::new();
    for case in ill_formed() {
        let (what, specs, family) = (case.what, case.specs(), case.family(&env));
        for (way, after, done) in ways(&env, &specs, &family) {
            match done {
                Ok(()) => faults.push(format!("{what}; {way}: accepted")),
                Err(KernelError::UnsupportedNestedInductive(_)) => {
                    faults.push(format!("{what}; {way}: no verdict"));
                }
                Err(_) if names(&after) != before => {
                    faults.push(format!("{what}; {way}: refused, and left something"));
                }
                Err(_) => {}
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} faults:\n  {}",
        faults.len(),
        faults.join("\n  ")
    );
}

/// The two functions that answer without installing give no family for an
/// ill-formed declaration either.
#[test]
fn no_family_is_handed_out_for_an_ill_formed_argument() {
    let env = env();
    let mut faults = Vec::new();
    for case in ill_formed() {
        let (what, specs, family) = (case.what, case.specs(), case.family(&env));
        if check_and_derive_family_nested(&env, &[], 0, &specs).is_ok() {
            faults.push(format!("{what}: check_and_derive_family_nested"));
        }
        if verify_nested_bundle(&env, &[], 0, &specs, &recursors(&family)).is_ok() {
            faults.push(format!("{what}: verify_nested_bundle"));
        }
    }
    assert!(faults.is_empty(), "accepted:\n  {}", faults.join("\n  "));
}

/// The well-formed neighbours of the families above, and families nested
/// through containers that use their parameters, are accepted on every way;
/// afterwards the environment holds the family and nothing else.
#[test]
fn well_formed_nested_families_are_accepted_and_leave_only_themselves() {
    let env = env();
    let t = || cnst("T");
    let l = |a: Expr| app(cnst("L"), &[a]);
    let beta = app(lam("y", cnst("B"), Expr::BVar(0)), &[cnst("b0")]);
    let mut cases: Vec<(&str, Vec<InductiveSpec>, usize)> = ill_formed()
        .into_iter()
        .map(|case| (case.what, case.neighbour(), 0))
        .collect();
    let used = [
        ("L T", pi("k", l(t()), t()), 1),
        ("L (L T)", pi("k", l(l(t())), t()), 2),
        (
            "Uses T b0",
            pi("x", app(cnst("Uses"), &[t(), cnst("b0")]), t()),
            1,
        ),
        (
            "an argument that is no normal form",
            pi("x", app(cnst("Uses"), &[t(), beta]), t()),
            1,
        ),
        (
            "a field that reduces to a nested occurrence's neighbour",
            pi(
                "x",
                app(lam("A", type0(), Expr::BVar(0)), &[t()]),
                pi("k", l(t()), t()),
            ),
            1,
        ),
    ];
    cases.extend(used.map(|(what, ctor_ty, k)| (what, t_spec(ctor_ty), k)));
    for (what, specs, num_nested) in cases {
        let family = family_of(&env, &specs);
        for (way, after, done) in ways(&env, &specs, &family) {
            if let Err(e) = done {
                panic!("{what}; {way}: {e:?}");
            }
            let mut added: Vec<String> = names(&after);
            let before = names(&env);
            added.retain(|name| !before.contains(name));
            assert_eq!(added.len(), family.len(), "{what}; {way}: {added:?}");
            assert!(added.contains(&"T".to_string()) && added.contains(&"T.mk".to_string()));
            assert!(
                !added.iter().any(|name| name.contains("_nested")),
                "{what}; {way}: {added:?}"
            );
            if num_nested > 0 {
                assert_eq!(family.len(), 3 + num_nested, "{what}: recursors");
            }
        }
    }
}

/// A family is judged as declared whether or not its names are free: with the
/// family in the environment already its derivation is the same, and the
/// install is what refuses the second one.
#[test]
fn a_family_declared_twice_is_refused_at_the_install() {
    let mut env = env();
    let specs = t_spec(pi("x", phantom(cnst("T"), cnst("b0")), cnst("T")));
    let family = family_of(&env, &specs);
    if let Err(e) = add_derived_family(&mut env, family.clone()) {
        panic!("{e:?}");
    }
    let before = names(&env);
    let again = verify_nested_bundle(&env, &[], 0, &specs, &recursors(&family))
        .unwrap_or_else(|e| panic!("{e:?}"));
    match add_derived_family(&mut env, again.into_constant_infos()) {
        Err(KernelError::Other(msg)) => {
            assert!(msg.contains("duplicate declaration"), "{msg}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(names(&env), before);
}

/// The install's check of an unsafe family is the one of a safe family: the
/// flag of its constants is no reason to refuse them.
#[test]
fn an_unsafe_nested_family_is_installed_like_a_safe_one() {
    let env = env();
    let specs = t_spec(pi("x", phantom(cnst("T"), cnst("b0")), cnst("T")));
    let marked_unsafe = |family: Vec<ConstantInfo>| -> Vec<ConstantInfo> {
        family
            .into_iter()
            .map(|mut ci| {
                match &mut ci {
                    ConstantInfo::Inductive(v) => v.is_unsafe = true,
                    ConstantInfo::Constructor(v) => v.is_unsafe = true,
                    ConstantInfo::Recursor(v) => v.is_unsafe = true,
                    other => panic!("not part of a family: {other:?}"),
                }
                ci
            })
            .collect()
    };
    let family = family_of(&env, &specs);
    let mut work = env.clone();
    if let Err(e) = add_derived_family(&mut work, marked_unsafe(family.clone())) {
        panic!("{e:?}");
    }
    let mut work = env.clone();
    let ill_typed = marked_unsafe(forged_family(&family, &[("b0", cnst("T"))]));
    assert!(add_derived_family(&mut work, ill_typed).is_err());
    assert_eq!(names(&work), names(&env));
}

/// Wherever a budget ends the install, it is refused and the environment is
/// the one it began with; an install that is accepted left some budget.
#[test]
fn an_install_cut_short_leaves_nothing() {
    let env = env();
    let before = names(&env);
    let specs = t_spec(pi("x", phantom(cnst("T"), cnst("b0")), cnst("T")));
    let family = family_of(&env, &specs);
    let mut faults = Vec::new();
    let mut accepted = false;
    for budget in 1..20_000 {
        let mut work = env.clone();
        fuel::set_budget(Some(budget));
        let done = add_derived_family(&mut work, family.clone());
        let spent = fuel::is_exhausted();
        fuel::set_budget(None);
        match done {
            Ok(()) if spent => faults.push(format!("budget {budget}: accepted, and spent")),
            Ok(()) => {
                accepted = true;
                break;
            }
            Err(e) if !spent => faults.push(format!("budget {budget}: {e:?}, not spent")),
            Err(_) if names(&work) != before => {
                faults.push(format!("budget {budget}: refused, and left something"));
            }
            Err(_) => {}
        }
    }
    assert!(
        faults.is_empty(),
        "{} faults, the first 10:\n  {}",
        faults.len(),
        faults[..faults.len().min(10)].join("\n  ")
    );
    assert!(accepted, "no budget below 20,000 was enough");
}

/// The same projection with the variable a parameter of `T`: such a family is
/// not un-nested, and its constructor type is refused by the type checker.
#[test]
fn a_projection_out_of_a_parameter_of_another_type_is_refused() {
    let env = env();
    let t_w = |i: u32| app(cnst("T"), &[Expr::BVar(i)]);
    let inner = Expr::Proj(n("C"), 0, Node::new(Expr::BVar(0)));
    let junk = Expr::Proj(n("C"), 0, Node::new(inner));
    let specs = vec![InductiveSpec::new(
        n("T"),
        pi("w", cnst("B"), type0()),
        vec![(
            n("T.mk"),
            pi("w", cnst("B"), pi("x", phantom(t_w(0), junk), t_w(1))),
        )],
    )];
    for (way, done) in [
        (
            "nested",
            check_and_derive_family_nested(&env, &[], 1, &specs).map(|_| ()),
        ),
        (
            "ordinary",
            check_and_derive_family(&env, &[], 1, &specs).map(|_| ()),
        ),
        (
            "bundle",
            verify_nested_bundle(&env, &[], 1, &specs, &[]).map(|_| ()),
        ),
    ] {
        assert!(
            !matches!(
                done,
                Ok(()) | Err(KernelError::UnsupportedNestedInductive(_))
            ),
            "{way}: {done:?}"
        );
    }
}
