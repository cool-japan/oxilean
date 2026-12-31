//! Bundles whose ill-formed part leaves no trace in what the kernel derives:
//! an argument a container does not use, and an occurrence that reduction
//! drops. Lean's kernel refuses each of them (`environment::add_inductive`:
//! the check of what the nested stage writes back, `is_nested_inductive_app`,
//! `check_uniform_ind_occs`); the replay must report each as rejected, leave
//! nothing of it in the environment, and accept the well-formed neighbours.
//!
//! The records of an ill-formed bundle are those of a well-formed one with
//! the marker `b0` (`n0` for a type) replaced throughout, which is what the
//! derivation of the ill-formed declaration writes. The kernel's side is in
//! `oxilean-kernel/tests/nested_restored.rs` and `uniform_occurrences.rs`.

use oxilean_export::{replay_decl, ExportDecl, InductiveBundle, ReplayOutcome, Replayer};
use oxilean_kernel::expr_util::replace_expr;
use oxilean_kernel::{
    check_and_derive_family, check_and_derive_family_nested, restore_nested, AxiomVal, BinderInfo,
    ConstantInfo, ConstantVal, DerivedFamily, Environment, Expr, InductiveSpec, Level, Name, Node,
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

fn type0() -> Expr {
    Expr::Sort(Level::succ(Level::zero()))
}

fn axiom(name: &str, ty: Expr) -> ExportDecl {
    ExportDecl::Axiom(AxiomVal {
        common: ConstantVal {
            name: n(name),
            level_params: vec![],
            ty,
        },
        is_unsafe: false,
    })
}

fn spec(name: &str, ty: Expr, ctor_ty: Expr) -> InductiveSpec {
    InductiveSpec::new(n(name), ty, vec![(n(&format!("{name}.mk")), ctor_ty)])
        .with_rec_name(Name::mk_str(n(name), "rec"))
}

fn records_of(family: DerivedFamily) -> InductiveBundle {
    let mut out = InductiveBundle {
        types: vec![],
        ctors: vec![],
        recs: vec![],
    };
    for ci in family.into_constant_infos() {
        match ci {
            ConstantInfo::Inductive(v) => out.types.push(v),
            ConstantInfo::Constructor(v) => out.ctors.push(v),
            ConstantInfo::Recursor(v) => out.recs.push(v),
            other => panic!("not part of a family: {other:?}"),
        }
    }
    out
}

/// Every expression of a bundle, changed by `f`.
fn mapped(mut b: InductiveBundle, f: &mut dyn FnMut(&Expr) -> Expr) -> InductiveBundle {
    for t in &mut b.types {
        t.common.ty = f(&t.common.ty);
    }
    for c in &mut b.ctors {
        c.common.ty = f(&c.common.ty);
    }
    for r in &mut b.recs {
        r.common.ty = f(&r.common.ty);
        for rule in &mut r.rules {
            rule.rhs = f(&rule.rhs);
        }
    }
    b
}

/// `b` with `junk` in the place of the marker, as it stands.
fn forged(b: InductiveBundle, marker: &str, junk: &Expr) -> InductiveBundle {
    mapped(b, &mut |e| {
        replace_expr(e, &mut |sub, _| match sub {
            Expr::Const(c, _) if *c == n(marker) => Some(junk.clone()),
            _ => None,
        })
    })
}

/// The records of a type without nesting, as the kernel derives them.
fn plain(env: &Environment, num_params: u32, spec: InductiveSpec) -> InductiveBundle {
    let name = spec.name.clone();
    records_of(
        check_and_derive_family(env, &[], num_params, &[spec])
            .unwrap_or_else(|e| panic!("{name}: {e:?}")),
    )
}

/// The records of `T : ty | mk : ctor_ty`, nested through a container, the
/// recursors under the names Lean's kernel gives them.
fn nested(env: &Environment, ty: Expr, ctor_ty: Expr) -> InductiveBundle {
    let (raw, expanded) = check_and_derive_family_nested(env, &[], 0, &[spec("T", ty, ctor_ty)])
        .unwrap_or_else(|e| panic!("T: {e:?}"));
    let expanded = expanded.unwrap_or_else(|| panic!("T is nested"));
    let mut out = records_of(restore_nested(raw, &expanded));
    let names: Vec<(Name, Name)> = out
        .recs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let last = match i {
                0 => "rec".to_string(),
                i => format!("rec_{i}"),
            };
            (r.common.name.clone(), Name::mk_str(n("T"), last))
        })
        .collect();
    for (r, (_, lean)) in out.recs.iter_mut().zip(&names) {
        r.common.name = lean.clone();
    }
    mapped(out, &mut |e| {
        replace_expr(e, &mut |sub, _| match sub {
            Expr::Const(c, levels) => names
                .iter()
                .find(|(from, _)| from == c)
                .map(|(_, to)| Expr::Const(to.clone(), levels.clone())),
            _ => None,
        })
    })
}

/// `B : Type`, `b0 b1 w0 : B`, `U n0 : Type`,
/// `Phantom (A : Type) (b : B) : Type | mk : Phantom A b`,
/// `C : Type | mk : B → C`.
fn prelude() -> Vec<ExportDecl> {
    let two = |inner: Expr| pi("A", type0(), pi("b", cnst("B"), inner));
    let phantom = spec(
        "Phantom",
        two(type0()),
        two(app(cnst("Phantom"), &[Expr::BVar(1), Expr::BVar(0)])),
    );
    let mut out = vec![
        axiom("B", type0()),
        axiom("b0", cnst("B")),
        axiom("b1", cnst("B")),
        axiom("w0", cnst("B")),
        axiom("U", type0()),
        axiom("n0", type0()),
    ];
    let env = replayer_with(&out).env().clone();
    out.push(ExportDecl::Inductive(plain(&env, 2, phantom)));
    let structure = spec("C", type0(), pi("val", cnst("B"), cnst("C")));
    out.push(ExportDecl::Inductive(plain(&env, 0, structure)));
    out
}

fn replayer_with(prelude: &[ExportDecl]) -> Replayer {
    let mut r = Replayer::new().unwrap_or_else(|e| panic!("replayer: {e}"));
    for d in prelude {
        let outcome = r.replay(d).outcome;
        assert!(outcome.is_checked(), "{}: {outcome:?}", d.primary_name());
    }
    r
}

/// `(fun _ : Type => U) dropped`.
fn erased(dropped: Expr) -> Expr {
    let f = Expr::Lam(
        BinderInfo::Default,
        n("_x"),
        Node::new(type0()),
        Node::new(cnst("U")),
    );
    app(f, &[dropped])
}

struct Case {
    what: &'static str,
    bundle: InductiveBundle,
    accepted: bool,
}

fn cases(env: &Environment) -> Vec<Case> {
    let t = || cnst("T");
    let phantom = |b: Expr| app(cnst("Phantom"), &[t(), b]);
    let direct = pi("x", phantom(cnst("b0")), t());
    let after_a_field = pi("b", cnst("B"), direct.clone());
    let in_a_field = pi("f", pi("b", cnst("B"), phantom(cnst("b0"))), t());
    let mut out = Vec::new();
    let mut nested_case =
        |what: &'static str, well_formed: &Expr, junk: Option<Expr>, is_unsafe: bool| {
            let mut bundle = nested(env, type0(), well_formed.clone());
            for ty in &mut bundle.types {
                ty.is_unsafe = is_unsafe;
            }
            for c in &mut bundle.ctors {
                c.is_unsafe = is_unsafe;
            }
            for r in &mut bundle.recs {
                r.is_unsafe = is_unsafe;
            }
            let accepted = junk.is_none();
            if let Some(junk) = junk {
                bundle = forged(bundle, "b0", &junk);
            }
            out.push(Case {
                what,
                bundle,
                accepted,
            });
        };
    nested_case("Phantom T b0", &direct, None, false);
    nested_case("Phantom T b0 after a field", &after_a_field, None, false);
    nested_case("Phantom T b0 in a field", &in_a_field, None, false);
    nested_case("Phantom T b0, unsafe", &direct, None, true);
    nested_case("Phantom T b1", &direct, None, false);
    nested_case("Phantom T T", &direct, Some(t()), false);
    nested_case("Phantom T T, unsafe", &direct, Some(t()), true);
    nested_case(
        "Phantom T (b0 b0)",
        &direct,
        Some(app(cnst("b1"), &[cnst("b1")])),
        false,
    );
    nested_case(
        "Phantom T b, b an earlier field",
        &after_a_field,
        Some(Expr::BVar(0)),
        false,
    );
    nested_case(
        "Phantom T b, b bound in the field",
        &in_a_field,
        Some(Expr::BVar(0)),
        false,
    );

    // `T : B → Type | mk : (w : B) → Phantom (T w) (C.0 (C.0 w)) → T w`,
    // from the same with the constants `w0` and `b0` in the two arguments.
    let t_of = |w: Expr| app(t(), &[w]);
    let indexed = nested(
        env,
        pi("w", cnst("B"), type0()),
        pi(
            "w",
            cnst("B"),
            pi(
                "x",
                app(cnst("Phantom"), &[t_of(cnst("w0")), cnst("b0")]),
                t_of(Expr::BVar(1)),
            ),
        ),
    );
    out.push(Case {
        what: "Phantom (T w0) b0 in T w",
        bundle: indexed.clone(),
        accepted: true,
    });
    let first = |e: Expr| Expr::Proj(n("C"), 0, Node::new(e));
    out.push(Case {
        what: "Phantom (T w) (C.0 (C.0 w)) in T w",
        bundle: forged(
            forged(indexed, "w0", &Expr::BVar(0)),
            "b0",
            &first(first(Expr::BVar(0))),
        ),
        accepted: false,
    });

    // `N (α : Type) : Type | mk : erased n0 → N α`
    let n_of = |a: Expr| app(cnst("N"), &[a]);
    let n_spec = spec(
        "N",
        pi("α", type0(), type0()),
        pi(
            "α",
            type0(),
            pi("x", erased(cnst("n0")), n_of(Expr::BVar(1))),
        ),
    );
    let with = |junk: Expr| {
        let mut b = forged(plain(env, 1, n_spec.clone()), "n0", &junk);
        // Lean reads the flag off the constructor type as written.
        b.types[0].is_rec = true;
        b
    };
    out.push(Case {
        what: "N, a field without N",
        bundle: plain(env, 1, n_spec.clone()),
        accepted: true,
    });
    out.push(Case {
        what: "N α dropped",
        // `α` is `#0` where the field's type stands; in the recursor's type
        // and rule it is another variable.
        bundle: {
            let mut own = plain(
                env,
                1,
                spec(
                    "N",
                    pi("α", type0(), type0()),
                    pi(
                        "α",
                        type0(),
                        pi("x", erased(n_of(Expr::BVar(0))), n_of(Expr::BVar(1))),
                    ),
                ),
            );
            own.types[0].is_rec = true;
            own
        },
        accepted: true,
    });
    out.push(Case {
        what: "N B dropped",
        bundle: with(n_of(cnst("B"))),
        accepted: false,
    });
    out.push(Case {
        what: "N (N B) dropped",
        bundle: with(n_of(n_of(cnst("B")))),
        accepted: false,
    });
    out
}

#[test]
fn an_ill_formed_part_that_leaves_no_trace_is_rejected() {
    let prelude = prelude();
    let base = replayer_with(&prelude).env().clone();
    let mut faults = Vec::new();
    for case in cases(&base) {
        let own: Vec<Name> = case
            .bundle
            .types
            .iter()
            .map(|t| t.common.name.clone())
            .chain(case.bundle.ctors.iter().map(|c| c.common.name.clone()))
            .chain(case.bundle.recs.iter().map(|r| r.common.name.clone()))
            .collect();
        let decl = ExportDecl::Inductive(case.bundle);

        let mut replayer = replayer_with(&prelude);
        let by_replayer = replayer.replay(&decl).outcome;
        let mut env = base.clone();
        let by_decl = replay_decl(&mut env, &decl).outcome;
        for (way, outcome, env) in [
            ("Replayer", by_replayer, replayer.env()),
            ("replay_decl", by_decl, &env),
        ] {
            let present = own.iter().filter(|name| env.contains(name)).count();
            let right = match &outcome {
                ReplayOutcome::Checked => case.accepted && present == own.len(),
                ReplayOutcome::Rejected { .. } => !case.accepted && present == 0,
                ReplayOutcome::Unsupported { .. } => false,
            };
            if !right {
                faults.push(format!(
                    "{}; {way}: {outcome:?}, {present} of {} constants",
                    case.what,
                    own.len()
                ));
            }
        }
    }
    assert!(faults.is_empty(), "faults:\n  {}", faults.join("\n  "));
}
