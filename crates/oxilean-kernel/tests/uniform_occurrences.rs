//! Every occurrence of a type being declared, in every constructor type as it
//! is written, is applied to the declaration's own parameters and universe
//! levels.
//!
//! The checks of a constructor's fields look at a field's type after
//! reduction, and reduction can drop an occurrence: `(fun _ => U) (N B)` is
//! `U`. Lean's kernel therefore looks at the constructor types as they are
//! written, before anything is reduced (`check_uniform_ind_occs`), and
//! refuses `N B` in the declaration of `N (α : Type)`.
//!
//! Held here for every public way to a constructor: the derivation, the
//! nested derivation, `check_constant_info` one constant at a time, and
//! `check_constant_infos_atomic`. And the occurrences Lean accepts — under
//! further binders, behind a reduction, with indices — are accepted.

use oxilean_kernel::declaration::{AxiomVal, ConstantInfo, ConstantVal};
use oxilean_kernel::expr_util::replace_expr;
use oxilean_kernel::{
    check_and_derive_family, check_and_derive_family_nested, check_constant_info,
    check_constant_infos_atomic, BinderInfo, Environment, Expr, InductiveSpec, KernelError, Level,
    Name, Node,
};

fn n(s: &str) -> Name {
    Name::from_str(s)
}

fn cnst(s: &str) -> Expr {
    Expr::Const(n(s), vec![])
}

fn at(s: &str, level: Level) -> Expr {
    Expr::Const(n(s), vec![level])
}

fn bv(i: u32) -> Expr {
    Expr::BVar(i)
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

fn sort(level: u32) -> Expr {
    Expr::Sort((0..level).fold(Level::zero(), |l, _| Level::succ(l)))
}

fn axiom(name: &str, ty: Expr) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: ConstantVal {
            name: n(name),
            level_params: vec![],
            ty,
        },
        is_unsafe: false,
    })
}

/// `U : Type`, `B : Type`, `b : B`.
fn env() -> Environment {
    let mut env = Environment::new();
    for ci in [
        axiom("U", sort(1)),
        axiom("B", sort(1)),
        axiom("b", cnst("B")),
    ] {
        env.add_constant(ci).unwrap_or_else(|e| panic!("{e}"));
    }
    env
}

/// `(fun _ : dom => U) dropped`, which reduces to `U`.
fn erased(dom: Expr, dropped: Expr) -> Expr {
    app(lam("_x", dom, cnst("U")), &[dropped])
}

/// A type of a block: its name, its type, its constructors.
type Declared<'a> = (&'a str, Expr, Vec<(&'a str, Expr)>);

/// A block of inductive types to declare.
struct Block {
    what: &'static str,
    lparams: Vec<Name>,
    num_params: u32,
    specs: Vec<InductiveSpec>,
}

fn block(what: &'static str, lparams: &[&str], num_params: u32, types: Vec<Declared<'_>>) -> Block {
    Block {
        what,
        lparams: lparams.iter().map(|p| n(p)).collect(),
        num_params,
        specs: types
            .into_iter()
            .map(|(name, ty, ctors)| {
                InductiveSpec::new(
                    n(name),
                    ty,
                    ctors.into_iter().map(|(c, t)| (n(c), t)).collect(),
                )
                .with_rec_name(Name::mk_str(n(name), "rec"))
            })
            .collect(),
    }
}

/// `N (α : Type) : Type | mk : field → N α`; `α` is `#0` in `field`.
fn one_field(what: &'static str, field: Expr) -> Block {
    let ctor = pi("α", sort(1), pi("x", field, app(cnst("N"), &[bv(1)])));
    block(
        what,
        &[],
        1,
        vec![("N", pi("α", sort(1), sort(1)), vec![("N.mk", ctor)])],
    )
}

/// Blocks with an occurrence that is not applied to the parameters and levels
/// of the declaration, in a place reduction drops. The rest of each is well
/// formed and every term in it is well typed.
fn not_uniform() -> Vec<Block> {
    let n_of = |a: Expr| app(cnst("N"), &[a]);
    let u = || Level::param(n("u"));
    vec![
        one_field("another parameter", erased(sort(1), n_of(cnst("B")))),
        one_field("no parameter", erased(pi("_", sort(1), sort(1)), cnst("N"))),
        one_field(
            "the parameter behind a reduction",
            erased(sort(1), n_of(app(lam("X", sort(1), bv(0)), &[bv(0)]))),
        ),
        one_field(
            "in the value of a let that is not used",
            Expr::Let(
                n("z"),
                Node::new(sort(1)),
                Node::new(n_of(cnst("B"))),
                Node::new(cnst("U")),
            ),
        ),
        one_field(
            "in the type of a lambda's binder",
            app(
                lam("f", pi("_", n_of(cnst("B")), cnst("B")), cnst("U")),
                &[lam("y", n_of(cnst("B")), cnst("b"))],
            ),
        ),
        one_field("applied to itself", erased(sort(1), n_of(n_of(bv(0))))),
        block(
            "a variable of an earlier field",
            &[],
            1,
            vec![(
                "N",
                pi("α", sort(1), sort(2)),
                vec![(
                    "N.mk",
                    pi(
                        "α",
                        sort(1),
                        pi(
                            "β",
                            sort(1),
                            pi("x", erased(sort(2), n_of(bv(0))), n_of(bv(2))),
                        ),
                    ),
                )],
            )],
        ),
        block(
            "the parameters exchanged",
            &[],
            2,
            vec![(
                "N",
                pi("α", sort(1), pi("β", sort(1), sort(1))),
                vec![(
                    "N.mk",
                    pi(
                        "α",
                        sort(1),
                        pi(
                            "β",
                            sort(1),
                            pi(
                                "x",
                                erased(sort(1), app(cnst("N"), &[bv(0), bv(1)])),
                                app(cnst("N"), &[bv(2), bv(1)]),
                            ),
                        ),
                    ),
                )],
            )],
        ),
        block(
            "another universe level",
            &["u"],
            1,
            vec![(
                "N",
                pi("α", sort(1), sort(1)),
                vec![(
                    "N.mk",
                    pi(
                        "α",
                        sort(1),
                        pi(
                            "x",
                            erased(sort(1), app(at("N", Level::zero()), &[bv(0)])),
                            app(at("N", u()), &[bv(1)]),
                        ),
                    ),
                )],
            )],
        ),
        block(
            "another parameter of a sibling",
            &[],
            1,
            vec![
                (
                    "N",
                    pi("α", sort(1), sort(1)),
                    vec![("N.mk", pi("α", sort(1), n_of(bv(0))))],
                ),
                (
                    "M",
                    pi("α", sort(1), sort(1)),
                    vec![(
                        "M.mk",
                        pi(
                            "α",
                            sort(1),
                            pi(
                                "x",
                                erased(sort(1), n_of(cnst("B"))),
                                app(cnst("M"), &[bv(1)]),
                            ),
                        ),
                    )],
                ),
            ],
        ),
        block(
            "another parameter, and an index",
            &[],
            1,
            vec![(
                "N",
                pi("α", sort(1), pi("i", cnst("B"), sort(1))),
                vec![(
                    "N.mk",
                    pi(
                        "α",
                        sort(1),
                        pi(
                            "x",
                            erased(sort(1), app(cnst("N"), &[cnst("B"), cnst("b")])),
                            app(cnst("N"), &[bv(1), cnst("b")]),
                        ),
                    ),
                )],
            )],
        ),
    ]
}

/// Blocks every occurrence of which is uniform, in the places where a pass
/// that reads the term wrongly would refuse one.
fn uniform() -> Vec<Block> {
    let n_of = |a: Expr| app(cnst("N"), &[a]);
    let u = || Level::param(n("u"));
    vec![
        one_field("no occurrence but the result", cnst("U")),
        one_field("a recursive field", n_of(bv(0))),
        one_field("dropped, with the parameter", erased(sort(1), n_of(bv(0)))),
        one_field(
            "a recursive field behind a reduction",
            app(lam("X", sort(1), bv(0)), &[n_of(bv(0))]),
        ),
        one_field(
            "a recursive field behind two reductions and a let",
            Expr::Let(
                n("Z"),
                Node::new(sort(1)),
                Node::new(n_of(bv(0))),
                Node::new(app(lam("X", sort(1), bv(0)), &[bv(0)])),
            ),
        ),
        one_field(
            "under the binders of a field",
            pi("y", cnst("B"), pi("z", cnst("B"), n_of(bv(2)))),
        ),
        one_field(
            "under a binder, dropped",
            pi("y", cnst("B"), erased(sort(1), n_of(bv(1)))),
        ),
        one_field(
            "under the binder of a lambda and of a let",
            app(
                lam(
                    "y",
                    cnst("B"),
                    Expr::Let(
                        n("z"),
                        Node::new(cnst("B")),
                        Node::new(bv(0)),
                        Node::new(n_of(bv(2))),
                    ),
                ),
                &[cnst("b")],
            ),
        ),
        block(
            "with an index",
            &[],
            1,
            vec![(
                "N",
                pi("α", sort(1), pi("i", cnst("B"), sort(1))),
                vec![(
                    "N.mk",
                    pi(
                        "α",
                        sort(1),
                        pi(
                            "i",
                            cnst("B"),
                            pi(
                                "x",
                                app(cnst("N"), &[bv(1), bv(0)]),
                                app(cnst("N"), &[bv(2), cnst("b")]),
                            ),
                        ),
                    ),
                )],
            )],
        ),
        block(
            "of a sibling, with levels and two parameters",
            &["u", "v"],
            2,
            {
                let ty = || {
                    pi(
                        "α",
                        Expr::Sort(Level::succ(u())),
                        pi("β", Expr::Sort(Level::succ(Level::param(n("v")))), sort(1)),
                    )
                };
                let of = |name: &str, a: u32, b: u32| {
                    app(
                        Expr::Const(n(name), vec![u(), Level::param(n("v"))]),
                        &[bv(a), bv(b)],
                    )
                };
                let ctor = |own: &str, other: &str| {
                    pi(
                        "α",
                        Expr::Sort(Level::succ(u())),
                        pi(
                            "β",
                            Expr::Sort(Level::succ(Level::param(n("v")))),
                            pi("x", of(other, 1, 0), of(own, 2, 1)),
                        ),
                    )
                };
                vec![
                    ("N", ty(), vec![("N.mk", ctor("N", "M"))]),
                    ("M", ty(), vec![("M.mk", ctor("M", "N"))]),
                ]
            },
        ),
    ]
}

/// What the block's `check_constant_info` way needs of a derivation: the
/// constants, one after the other. Where the block has no derivation, they are
/// those of the same block without its dropped occurrences, put back.
fn constants(env: &Environment, block: &Block) -> Vec<ConstantInfo> {
    let family: Vec<Name> = block.specs.iter().map(|s| s.name.clone()).collect();
    // `(fun _ : dom => U) x` and `let _ := x; U` for `U`, and back.
    let drops = |e: &Expr| -> bool {
        match e {
            Expr::App(f, _) => {
                matches!(&**f, Expr::Lam(_, _, _, body) if **body == cnst("U"))
            }
            Expr::Let(_, _, _, body) => **body == cnst("U"),
            _ => false,
        }
    };
    let mut dropped: Vec<InductiveSpec> = block.specs.clone();
    for spec in &mut dropped {
        for (_, ty) in &mut spec.ctors {
            *ty = replace_expr(ty, &mut |sub, _| drops(sub).then(|| cnst("U")));
        }
    }
    let made = check_and_derive_family(env, &block.lparams, block.num_params, &dropped)
        .unwrap_or_else(|e| panic!("{}: {e:?}", block.what));
    // Lean reads the two flags off the constructor types as written.
    let (mut is_rec, mut is_reflexive) = (false, false);
    for (_, ty) in block.specs.iter().flat_map(|s| s.ctors.iter()) {
        let mut cur = ty;
        while let Expr::Pi(_, _, dom, body) = cur {
            if names_one_of(dom, &family) {
                is_rec = true;
                is_reflexive |= matches!(&**dom, Expr::Pi(..));
            }
            cur = &**body;
        }
    }
    let mut out = made.into_constant_infos();
    for ci in &mut out {
        match ci {
            ConstantInfo::Inductive(v) => {
                (v.is_rec, v.is_reflexive) = (is_rec, is_reflexive);
            }
            ConstantInfo::Constructor(v) => {
                if let Some((_, ty)) = block
                    .specs
                    .iter()
                    .flat_map(|s| s.ctors.iter())
                    .find(|(name, _)| *name == v.common.name)
                {
                    v.common.ty = ty.clone();
                }
            }
            _ => {}
        }
    }
    out
}

/// Whether `e` names one of `names`.
fn names_one_of(e: &Expr, names: &[Name]) -> bool {
    let mut found = false;
    let _ = replace_expr(e, &mut |sub, _| {
        if let Expr::Const(c, _) = sub {
            found |= names.contains(c);
        }
        None
    });
    found
}

/// The ways to a constructor of `block`, each with its answer and the
/// environment it ends with.
fn ways(block: &Block) -> Vec<(&'static str, Environment, Result<(), KernelError>)> {
    let mut out = Vec::new();
    let env = env();

    let done = check_and_derive_family(&env, &block.lparams, block.num_params, &block.specs);
    out.push(("check_and_derive_family", env.clone(), done.map(|_| ())));

    let done = check_and_derive_family_nested(&env, &block.lparams, block.num_params, &block.specs);
    out.push((
        "check_and_derive_family_nested",
        env.clone(),
        done.map(|_| ()),
    ));

    let group = constants(&env, block);
    let mut work = env.clone();
    let mut done = Ok(());
    for ci in &group {
        // The types first; the constructors are what is asked about here.
        if done.is_ok() && !matches!(ci, ConstantInfo::Recursor(_)) {
            done = check_constant_info(&mut work, ci.clone());
        }
    }
    out.push(("check_constant_info", work, done));
    out
}

/// The constructor with the occurrence is refused on every way, with a reason
/// that names what is wrong, and does not come into the environment.
#[test]
fn an_occurrence_with_other_parameters_or_levels_is_refused() {
    let mut faults = Vec::new();
    for block in not_uniform() {
        let last = block
            .specs
            .last()
            .and_then(|s| s.ctors.last())
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| panic!("{}: a constructor", block.what));
        for (way, after, done) in ways(&block) {
            match done {
                Err(KernelError::InvalidInductive(why))
                    if why.contains("invalid occurrence of") && !after.contains(&last) => {}
                other => faults.push(format!(
                    "{}; {way}: {other:?}, the constructor declared: {}",
                    block.what,
                    after.contains(&last)
                )),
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

/// The same as one group: nothing of it stays.
#[test]
fn a_group_with_such_an_occurrence_leaves_nothing() {
    let mut faults = Vec::new();
    for block in not_uniform() {
        let env = env();
        let group = constants(&env, &block);
        let declared: Vec<Name> = group.iter().map(|ci| ci.name().clone()).collect();
        let mut work = env.clone();
        let done = check_constant_infos_atomic(&mut work, group);
        let left = declared.iter().filter(|name| work.contains(name)).count();
        if done.is_ok() || left > 0 {
            faults.push(format!("{}: {done:?}, {left} constants", block.what));
        }
    }
    assert!(faults.is_empty(), "faults:\n  {}", faults.join("\n  "));
}

/// What Lean accepts is accepted, on every way and as a group.
#[test]
fn uniform_occurrences_are_accepted_wherever_they_stand() {
    let mut faults = Vec::new();
    for block in uniform() {
        for (way, _, done) in ways(&block) {
            if let Err(e) = done {
                faults.push(format!("{}; {way}: {e:?}", block.what));
            }
        }
        let mut work = env();
        let made = check_and_derive_family(&work, &block.lparams, block.num_params, &block.specs);
        let done = made.and_then(|family| {
            check_constant_infos_atomic(&mut work, family.into_constant_infos())
        });
        if let Err(e) = done {
            faults.push(format!("{}; as a group: {e:?}", block.what));
        }
    }
    assert!(faults.is_empty(), "refused:\n  {}", faults.join("\n  "));
}
