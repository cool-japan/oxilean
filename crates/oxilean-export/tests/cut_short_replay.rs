//! The replay drivers and a check that a limit cut short: whatever limit
//! fires, and wherever, a declaration is reported `Checked` only when no
//! budget was spent on it, and a declaration that is not `Checked` leaves no
//! name in the environment. The kernel's side is in
//! `oxilean-kernel/tests/cut_short_checks.rs`.

use std::time::Duration;

use oxilean_export::{
    limit_reached, replay_decl, ExportDecl, InductiveBundle, ReplayOutcome, Replayer,
    DEFERRED_DEPENDENCY, REDUCTION_LIMIT, RESOURCE_LIMIT,
};
use oxilean_kernel::env::quot_lean::quot_constants;
use oxilean_kernel::env::{
    canonical_quot_sound_level_params, canonical_quot_sound_type, KernelEnv,
};
use oxilean_kernel::inductive::lean::{add_inductive, Constructor, InductiveDecl, InductiveType};
use oxilean_kernel::{
    deadline, fuel, AxiomVal, BinderInfo, ConstantInfo, ConstantVal, ConstructorVal,
    DefinitionSafety, DefinitionVal, Environment, Expr, InductiveVal, Level, Literal, Name, Node,
    QuotVal, ReducibilityHint,
};

/// How many questions pass between two readings of the clock.
const TICKS: u32 = 1024;

fn n(s: &str) -> Name {
    Name::from_str(s)
}

fn cnst(s: &str) -> Expr {
    Expr::Const(n(s), vec![])
}

fn app(f: Expr, a: Expr) -> Expr {
    Expr::App(Node::new(f), Node::new(a))
}

fn pi(bi: BinderInfo, name: &str, dom: Expr, cod: Expr) -> Expr {
    Expr::Pi(bi, n(name), Node::new(dom), Node::new(cod))
}

fn arrow(name: &str, dom: Expr, cod: Expr) -> Expr {
    pi(BinderInfo::Default, name, dom, cod)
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

fn common(name: &str, level_params: Vec<Name>, ty: Expr) -> ConstantVal {
    ConstantVal {
        name: n(name),
        level_params,
        ty,
    }
}

fn axiom(name: &str, level_params: Vec<Name>, ty: Expr) -> ExportDecl {
    ExportDecl::Axiom(AxiomVal {
        common: common(name, level_params, ty),
        is_unsafe: false,
    })
}

fn definition(name: &str, ty: Expr, value: Expr) -> ExportDecl {
    ExportDecl::Definition(DefinitionVal {
        common: common(name, vec![], ty),
        value,
        hints: ReducibilityHint::Abbrev,
        safety: DefinitionSafety::Safe,
        all: vec![n(name)],
    })
}

/// The bundle Lean's export carries for a block of one type, as the kernel
/// makes it over `env`.
fn bundle(
    env: &dyn KernelEnv,
    lparams: &[&str],
    nparams: u64,
    name: &str,
    ty: Expr,
    ctors: &[(&str, Expr)],
) -> ExportDecl {
    let decl = InductiveDecl {
        lparams: lparams.iter().map(|p| n(p)).collect(),
        nparams,
        types: vec![InductiveType {
            name: n(name),
            ty,
            ctors: ctors
                .iter()
                .map(|(c, t)| Constructor {
                    name: n(c),
                    ty: t.clone(),
                })
                .collect(),
        }],
        is_unsafe: false,
    };
    let made = add_inductive(env, &decl).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let mut out = InductiveBundle {
        types: vec![],
        ctors: vec![],
        recs: vec![],
    };
    for ci in made.into_constants() {
        match ci {
            ConstantInfo::Inductive(v) => out.types.push(v),
            ConstantInfo::Constructor(v) => out.ctors.push(v),
            ConstantInfo::Recursor(v) => out.recs.push(v),
            other => panic!("not part of a block: {other:?}"),
        }
    }
    ExportDecl::Inductive(out)
}

/// `inductive Eq.{u_1} {α : Sort u_1} (a : α) : α → Prop | refl : Eq a a`.
fn eq_bundle() -> ExportDecl {
    let u1 = Level::param(n("u_1"));
    let sort = Expr::Sort(u1.clone());
    bundle(
        &Environment::new(),
        &["u_1"],
        2,
        "Eq",
        pi(
            BinderInfo::Implicit,
            "α",
            sort.clone(),
            arrow(
                "a",
                Expr::BVar(0),
                arrow("b", Expr::BVar(1), Expr::Sort(Level::zero())),
            ),
        ),
        &[(
            "Eq.refl",
            pi(
                BinderInfo::Implicit,
                "α",
                sort,
                arrow(
                    "a",
                    Expr::BVar(0),
                    app(
                        app(
                            app(Expr::Const(n("Eq"), vec![u1]), Expr::BVar(1)),
                            Expr::BVar(0),
                        ),
                        Expr::BVar(0),
                    ),
                ),
            ),
        )],
    )
}

/// The four `quot` records, over an environment with `Eq`.
fn quot_records(env: &dyn KernelEnv) -> Vec<ExportDecl> {
    quot_constants(env)
        .unwrap_or_else(|e| panic!("quot: {e:?}"))
        .into_constants()
        .into_iter()
        .map(|ci| match ci {
            ConstantInfo::Quotient(q) => ExportDecl::Quot(QuotVal {
                common: q.common,
                kind: q.kind,
            }),
            other => panic!("not a quotient primitive: {other:?}"),
        })
        .collect()
}

fn disarm() {
    fuel::set_budget(None);
    deadline::set_deadline(None);
}

/// A replayer that holds `prelude`, with no budget.
fn replayer_with(prelude: &[ExportDecl]) -> Replayer {
    let mut r = Replayer::new().unwrap_or_else(|e| panic!("replayer: {e}"));
    for d in prelude {
        let outcome = r.replay(d).outcome;
        assert!(outcome.is_checked(), "{}: {outcome:?}", d.primary_name());
    }
    r
}

/// The constants a record declares.
fn names_of(decl: &ExportDecl) -> Vec<Name> {
    match decl {
        ExportDecl::Inductive(b) => b
            .types
            .iter()
            .map(|t| t.common.name.clone())
            .chain(b.ctors.iter().map(|c| c.common.name.clone()))
            .chain(b.recs.iter().map(|r| r.common.name.clone()))
            .collect(),
        other => vec![other.primary_name()],
    }
}

// ---------------------------------------------------------------------------
// F-1 through the drivers
// ---------------------------------------------------------------------------

/// `N : Type` and `inductive S : Sort (imax 1 0) | mk : N → S`: a
/// proposition with a data field.
fn proof_of_data() -> Vec<ExportDecl> {
    let nat = axiom("N", vec![], type0());
    let r = replayer_with(std::slice::from_ref(&nat));
    let one = Level::succ(Level::zero());
    let s = bundle(
        r.env(),
        &[],
        0,
        "S",
        Expr::Sort(Level::imax(one, Level::zero())),
        &[("S.mk", arrow("x", cnst("N"), cnst("S")))],
    );
    vec![nat, s]
}

/// `f : N → … → S → N := fun _ … h => h.0`, with `padding` leading binders
/// (they only put questions before the one that matters).
fn data_out_of_a_proof(padding: usize) -> ExportDecl {
    let mut ty = arrow("h", cnst("S"), cnst("N"));
    let mut value = lam(
        "h",
        cnst("S"),
        Expr::Proj(n("S"), 0, Node::new(Expr::BVar(0))),
    );
    for _ in 0..padding {
        ty = arrow("x", cnst("N"), ty);
        value = lam("x", cnst("N"), value);
    }
    definition("f", ty, value)
}

#[test]
fn data_out_of_a_proof_is_never_checked_by_replay_decl() {
    let prelude = proof_of_data();
    let f = data_out_of_a_proof(0);
    let mut checked = Vec::new();
    for asked in 0..TICKS {
        let mut env = replayer_with(&prelude).into_env();
        disarm();
        deadline::set_deadline(Some(Duration::ZERO));
        for _ in 0..asked {
            let _ = deadline::is_expired();
        }
        let outcome = replay_decl(&mut env, &f).outcome;
        disarm();
        if outcome.is_checked() || env.contains(&n("f")) {
            checked.push(TICKS - asked);
        }
    }
    assert!(
        checked.is_empty(),
        "`f : S → N := fun h => h.0` reported Checked with the deadline expiring at question \
         {checked:?} of its check"
    );
}

/// The same through `Replayer`, which arms the deadline itself: what moves
/// the point of expiry is the declaration.
#[test]
fn data_out_of_a_proof_is_never_checked_by_the_replayer() {
    // The padded terms are deep; the check recurses on them.
    let run = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(replay_the_padded_declarations)
        .unwrap_or_else(|e| panic!("thread: {e}"));
    if let Err(panic) = run.join() {
        std::panic::resume_unwind(panic);
    }
}

fn replay_the_padded_declarations() {
    let prelude = proof_of_data();
    let mut checked = Vec::new();
    for padding in 0..400 {
        let f = data_out_of_a_proof(padding);
        let mut r = replayer_with(&prelude);
        let without = r.replay(&f).outcome;
        assert!(
            matches!(&without, ReplayOutcome::Rejected { reason }
                if reason.contains("data cannot be projected out of a proof")),
            "padding {padding}, no deadline: {without:?}"
        );
        let mut r = replayer_with(&prelude);
        r.set_per_decl_time_budget(Some(Duration::ZERO));
        let outcome = r.replay(&f).outcome;
        if outcome.is_checked() || r.env().contains(&n("f")) {
            checked.push(padding);
        }
    }
    assert!(
        checked.is_empty(),
        "reported Checked under a deadline, with {checked:?} leading binders"
    );
}

// ---------------------------------------------------------------------------
// The converse, through the drivers
// ---------------------------------------------------------------------------

/// Replay `decl` after `prelude` under every fuel budget up to its cost, and
/// under a deadline that expires at every one of `TICKS` points, by
/// `replay_decl` and by `Replayer` (fuel; it arms the deadline itself).
fn assert_never_checked_with_a_budget_spent(prelude: &[ExportDecl], decl: &ExportDecl) {
    let what = decl.primary_name();
    let own = names_of(decl);
    let fresh = || replayer_with(prelude);
    let present = |env: &Environment| own.iter().any(|m| env.contains(m));
    let base = fresh();
    assert!(!present(base.env()));
    let mut r = fresh();
    r.set_per_decl_fuel(Some(u64::MAX / 2));
    assert!(r.replay(decl).outcome.is_checked(), "{what}");
    let cost = fuel::used();
    disarm();
    assert!(cost > 0, "{what} charges nothing");

    let mut faults: Vec<String> = Vec::new();
    let (mut accepted, mut cut) = (0, 0);
    let mut hold =
        |at: String, outcome: ReplayOutcome, env: &Environment, spent: bool| match outcome {
            ReplayOutcome::Checked => {
                accepted += 1;
                if spent {
                    faults.push(format!("{at}: Checked with the budget spent"));
                }
                if !own.iter().all(|m| env.contains(m)) {
                    faults.push(format!("{at}: Checked and not in the environment"));
                }
            }
            ReplayOutcome::Unsupported { feature } => {
                cut += 1;
                if feature != RESOURCE_LIMIT {
                    faults.push(format!("{at}: named {feature}"));
                }
                if present(env) {
                    faults.push(format!("{at}: a name was left in the environment"));
                }
            }
            ReplayOutcome::Rejected { reason } => {
                faults.push(format!("{at}: a limit reported as a rejection: {reason}"));
            }
        };
    for budget in 1..=cost + 1 {
        let mut r = fresh();
        r.set_per_decl_fuel(Some(budget));
        let outcome = r.replay(decl).outcome;
        let spent = fuel::used() >= budget;
        disarm();
        hold(format!("Replayer, fuel {budget}"), outcome, r.env(), spent);

        let mut env = fresh().into_env();
        fuel::set_budget(Some(budget));
        let outcome = replay_decl(&mut env, decl).outcome;
        let spent = fuel::used() >= budget;
        disarm();
        hold(format!("replay_decl, fuel {budget}"), outcome, &env, spent);
    }
    for asked in 0..TICKS {
        let mut env = fresh().into_env();
        disarm();
        deadline::set_deadline(Some(Duration::ZERO));
        for _ in 0..asked {
            let _ = deadline::is_expired();
        }
        let outcome = replay_decl(&mut env, decl).outcome;
        // A deadline of zero has passed before the first question.
        disarm();
        hold(
            format!("replay_decl, deadline at question {}", TICKS - asked),
            outcome,
            &env,
            true,
        );
    }
    let shown = faults.len().min(20);
    assert!(
        faults.is_empty(),
        "{what} (cost {cost}): {} faults, the first {shown}:\n  {}",
        faults.len(),
        faults[..shown].join("\n  ")
    );
    assert!(accepted > 0 && cut > 0, "{what}: the sweep saw both sides");
}

#[test]
fn a_definition_is_never_checked_with_a_budget_spent() {
    let prelude = [axiom("N", vec![], type0())];
    // The inferred type is the declared one as written: the last question
    // asks no limit.
    let id = definition(
        "id",
        arrow("x", cnst("N"), cnst("N")),
        lam("x", cnst("N"), Expr::BVar(0)),
    );
    assert_never_checked_with_a_budget_spent(&prelude, &id);
}

#[test]
fn a_bundle_is_never_checked_with_a_budget_spent() {
    // inductive B : Type | leaf : B | node : B → B
    let b = bundle(
        &Environment::new(),
        &[],
        0,
        "B",
        type0(),
        &[
            ("B.leaf", cnst("B")),
            ("B.node", arrow("b", cnst("B"), cnst("B"))),
        ],
    );
    assert_never_checked_with_a_budget_spent(&[], &b);
}

#[test]
fn a_quot_record_is_never_checked_with_a_budget_spent() {
    let eq = eq_bundle();
    let env = replayer_with(std::slice::from_ref(&eq)).into_env();
    let quots = quot_records(&env);
    // The first record: the kernel makes its primitives.
    assert_never_checked_with_a_budget_spent(std::slice::from_ref(&eq), &quots[0]);
}

/// A later `quot` record is held against a primitive the kernel made at the
/// first one: the comparison alone is its check.
#[test]
fn a_later_quot_record_is_never_checked_with_a_budget_spent() {
    let eq = eq_bundle();
    let env = replayer_with(std::slice::from_ref(&eq)).into_env();
    let quots = quot_records(&env);
    let prelude = [eq, quots[0].clone()];
    let mut faults = Vec::new();
    for budget in 1..200 {
        let mut r = replayer_with(&prelude);
        r.set_per_decl_fuel(Some(budget));
        let outcome = r.replay(&quots[1]).outcome;
        let spent = fuel::used() >= budget;
        disarm();
        match outcome {
            ReplayOutcome::Checked if spent => faults.push(budget),
            ReplayOutcome::Rejected { reason } => {
                panic!("fuel {budget}: a limit reported as a rejection: {reason}")
            }
            _ => {}
        }
    }
    assert!(
        faults.is_empty(),
        "`Quot.mk` reported Checked with the budget spent, at fuel {faults:?}"
    );
}

/// `Quot.sound` with a statement that is the canonical one only up to
/// unfolding: the comparison needs the kernel, and a comparison a limit cut
/// short is not a rejection.
#[test]
fn quot_sound_under_a_spent_budget_is_not_rejected() {
    let eq = eq_bundle();
    let env = replayer_with(std::slice::from_ref(&eq)).into_env();
    let mut prelude = vec![eq];
    prelude.extend(quot_records(&env));
    // wrap : Prop → Prop := fun p => p, around the whole statement.
    prelude.push(definition(
        "wrap",
        arrow("p", Expr::Sort(Level::zero()), Expr::Sort(Level::zero())),
        lam("p", Expr::Sort(Level::zero()), Expr::BVar(0)),
    ));
    let sound = axiom(
        "Quot.sound",
        canonical_quot_sound_level_params(),
        app(cnst("wrap"), canonical_quot_sound_type()),
    );
    let mut r = replayer_with(&prelude);
    let outcome = r.replay(&sound).outcome;
    assert!(outcome.is_checked(), "without a budget: {outcome:?}");
    let mut limited = 0;
    for budget in 1..400 {
        let mut r = replayer_with(&prelude);
        r.set_per_decl_fuel(Some(budget));
        let by_replayer = r.replay(&sound).outcome;
        disarm();
        let mut env = replayer_with(&prelude).into_env();
        fuel::set_budget(Some(budget));
        let by_decl = replay_decl(&mut env, &sound).outcome;
        disarm();
        for outcome in [by_replayer, by_decl] {
            match outcome {
                ReplayOutcome::Rejected { reason } => {
                    panic!("fuel {budget}: a limit reported as a rejection: {reason}")
                }
                ReplayOutcome::Unsupported { feature } => {
                    assert_eq!(feature, RESOURCE_LIMIT);
                    limited += 1;
                }
                ReplayOutcome::Checked => {}
            }
        }
    }
    assert!(limited > 0, "no budget cut the comparison short");
}

/// A declaration the kernel refuses for a fault of its own, with the deadline
/// passed before the refusal and never looked at on the way: the verdict is
/// the limit's, as it is for one the kernel accepts. Without a deadline it is
/// rejected.
#[test]
fn a_refusal_after_the_deadline_is_reported_as_the_limit() {
    let prelude = [
        axiom("N", vec![], type0()),
        axiom("M", vec![], type0()),
        axiom("m", vec![], cnst("M")),
    ];
    // bad : N := m
    let bad = definition("bad", cnst("N"), cnst("m"));
    let mut r = replayer_with(&prelude);
    let genuine = r.replay(&bad).outcome;
    assert!(genuine.is_rejected(), "without a deadline: {genuine:?}");

    let limit = ReplayOutcome::Unsupported {
        feature: RESOURCE_LIMIT,
    };
    let mut r = replayer_with(&prelude);
    r.set_per_decl_time_budget(Some(Duration::ZERO));
    let by_replayer = r.replay(&bad).outcome;
    disarm();
    let mut others = Vec::new();
    for asked in 0..TICKS {
        let mut env = replayer_with(&prelude).into_env();
        deadline::set_deadline(Some(Duration::ZERO));
        for _ in 0..asked {
            let _ = deadline::is_expired();
        }
        let outcome = replay_decl(&mut env, &bad).outcome;
        disarm();
        if outcome != limit {
            others.push((TICKS - asked, outcome));
        }
    }
    assert_eq!(by_replayer, limit, "by Replayer");
    assert!(
        others.is_empty(),
        "by replay_decl, {} of {TICKS} points of expiry gave another verdict, the first: {:?}",
        others.len(),
        others.first()
    );
}

/// The primitives of the quotient need `Eq`. When `Eq` is unsupported at a
/// limit, so are the `quot` records, as dependents of it: nothing of a valid
/// file is `Rejected` because a budget was small.
#[test]
fn quot_records_after_an_unsupported_eq_are_deferred() {
    let eq = eq_bundle();
    let quots = quot_records(replayer_with(std::slice::from_ref(&eq)).env());
    let mut r = replayer_with(&[]);
    r.set_per_decl_fuel(Some(1));
    let outcome = r.replay(&eq).outcome;
    assert_eq!(
        outcome,
        ReplayOutcome::Unsupported {
            feature: RESOURCE_LIMIT
        }
    );
    r.set_per_decl_fuel(None);
    for record in &quots {
        let outcome = r.replay(record).outcome;
        assert_eq!(
            outcome,
            ReplayOutcome::Unsupported {
                feature: DEFERRED_DEPENDENCY
            },
            "{}",
            record.primary_name()
        );
    }
    disarm();
}

/// What stays a rejection: a `quot` record of a file that never declares
/// `Eq`, and one after an `Eq` that was itself rejected.
#[test]
fn quot_records_without_eq_are_rejected() {
    let eq = eq_bundle();
    let quots = quot_records(replayer_with(std::slice::from_ref(&eq)).env());
    let mut r = replayer_with(&[]);
    match r.replay(&quots[0]).outcome {
        ReplayOutcome::Rejected { reason } => assert!(
            reason.contains("UnknownConstant") && reason.contains("Eq"),
            "{reason}"
        ),
        other => panic!("no Eq in the file: {other:?}"),
    }
    let mut r = replayer_with(&[]);
    let bad_eq = definition("Eq", type0(), type0());
    assert!(r.replay(&bad_eq).outcome.is_rejected());
    match r.replay(&quots[0]).outcome {
        ReplayOutcome::Rejected { reason } => {
            assert_eq!(reason, "depends on rejected declaration 'Eq'");
        }
        other => panic!("after a rejected Eq: {other:?}"),
    }
}

/// An unsafe block whose field is recursive behind a literal too large to
/// compute (`1 <<< 20,000,000`): whether it is recursive cannot be told, and
/// the block is reported as a limit, not checked with a recursor that lacks
/// the induction hypothesis.
#[test]
fn a_field_behind_a_literal_too_large_is_reported_as_a_limit() {
    let nat = bundle(
        &Environment::new(),
        &[],
        0,
        "Nat",
        type0(),
        &[
            ("Nat.zero", cnst("Nat")),
            ("Nat.succ", arrow("n", cnst("Nat"), cnst("Nat"))),
        ],
    );
    let shift = axiom(
        "Nat.shiftLeft",
        vec![],
        arrow("a", cnst("Nat"), arrow("b", cnst("Nat"), cnst("Nat"))),
    );
    let prelude = [nat, shift];
    // I.mk : Nat.rec (fun _ => Type) Nat (fun _ _ => I) (1 <<< by) -> I
    let mk = |by: u64| {
        let two = Level::succ(Level::succ(Level::zero()));
        let number = |v| Expr::Lit(Literal::nat(v));
        let field = [
            lam("_", cnst("Nat"), type0()),
            cnst("Nat"),
            lam("_", cnst("Nat"), lam("_", type0(), cnst("I"))),
            app(app(cnst("Nat.shiftLeft"), number(1)), number(by)),
        ]
        .into_iter()
        .fold(Expr::Const(n("Nat.rec"), vec![two]), app);
        arrow("x", field, cnst("I"))
    };
    let near = bundle(
        replayer_with(&prelude).env(),
        &[],
        0,
        "I",
        type0(),
        &[("I.mk", mk(10))],
    );
    let ExportDecl::Inductive(mut far) = near else {
        panic!("a bundle");
    };
    far.types[0].is_unsafe = true;
    far.ctors[0].is_unsafe = true;
    far.recs[0].is_unsafe = true;
    let mut r = replayer_with(&prelude);
    let near = r.replay(&ExportDecl::Inductive(far.clone())).outcome;
    assert!(near.is_checked(), "1 <<< 10: {near:?}");

    far.ctors[0].common.ty = mk(20_000_000);
    let mut r = replayer_with(&prelude);
    let outcome = r.replay(&ExportDecl::Inductive(far)).outcome;
    assert_eq!(
        outcome,
        ReplayOutcome::Unsupported {
            feature: REDUCTION_LIMIT
        }
    );
    assert!(!r.env().contains(&n("I")));
}

/// `N` and `n1 : N`, `Nat` and the two literal operations as axioms.
fn literal_prelude() -> Vec<ExportDecl> {
    let nat = bundle(
        &Environment::new(),
        &[],
        0,
        "Nat",
        type0(),
        &[
            ("Nat.zero", cnst("Nat")),
            ("Nat.succ", arrow("n", cnst("Nat"), cnst("Nat"))),
        ],
    );
    let op = || arrow("a", cnst("Nat"), arrow("b", cnst("Nat"), cnst("Nat")));
    vec![
        nat,
        axiom("Nat.pow", vec![], op()),
        axiom("Nat.shiftLeft", vec![], op()),
        axiom("N", vec![], type0()),
        axiom("n1", vec![], cnst("N")),
    ]
}

/// `op a by`, on literals.
fn literal_op(op: &str, a: u64, by: u64) -> Expr {
    let number = |v| Expr::Lit(Literal::nat(v));
    app(app(cnst(op), number(a)), number(by))
}

/// `Nat.rec.{l+2} (fun _ => Sort (l+1)) zero (fun _ _ => target) major`:
/// `target`, once `major` is computed to a positive literal.
fn behind(level: Level, zero: Expr, target: Expr, major: Expr) -> Expr {
    let sort = Expr::Sort(level.clone());
    [
        lam("_", cnst("Nat"), sort.clone()),
        zero,
        lam("_", cnst("Nat"), lam("_", sort, target)),
        major,
    ]
    .into_iter()
    .fold(Expr::Const(n("Nat.rec"), vec![Level::succ(level)]), app)
}

/// A correct record that the kernel cannot follow because a literal operation
/// has a result of more than 2^24 bits is a named limit, not a rejection:
/// Lean's kernel computes these (its bound is the size of the result in
/// memory, 128 MiB unless it is told otherwise: `type_checker.cpp`,
/// `reduce_pow` and `reduce_shiftLeft`). Under the bound the same records are
/// checked.
#[test]
fn a_correct_record_behind_a_literal_too_large_is_a_limit_not_a_rejection() {
    let one = || Level::succ(Level::zero());
    let two = || Level::succ(one());
    let prelude = literal_prelude();
    let block = |ty: Expr, field: Expr| {
        ExportDecl::Inductive(InductiveBundle {
            types: vec![InductiveVal {
                common: common("I", vec![], ty),
                num_params: 0,
                num_indices: 0,
                all: vec![n("I")],
                ctors: vec![n("I.mk")],
                num_nested: 0,
                is_rec: false,
                is_unsafe: false,
                is_reflexive: false,
                is_prop: false,
            }],
            ctors: vec![ConstructorVal {
                common: common("I.mk", vec![], arrow("x", field, cnst("I"))),
                induct: n("I"),
                cidx: 0,
                num_params: 0,
                num_fields: 1,
                is_unsafe: false,
            }],
            recs: vec![],
        })
    };
    let mut faults = Vec::new();
    for (op, a, by) in [
        ("Nat.pow", 2, 16_777_214),
        ("Nat.pow", 2, 20_000_000),
        ("Nat.shiftLeft", 1, 20_000_000),
    ] {
        let hidden_n = |by| behind(one(), cnst("Nat"), cnst("N"), literal_op(op, a, by));
        let records = |by| {
            [
                ("a definition", definition("d", hidden_n(by), cnst("n1"))),
                (
                    "a recursive field",
                    block(
                        type0(),
                        behind(one(), cnst("Nat"), cnst("I"), literal_op(op, a, by)),
                    ),
                ),
                (
                    "a sort",
                    block(
                        behind(two(), type0(), type0(), literal_op(op, a, by)),
                        cnst("N"),
                    ),
                ),
            ]
        };
        // The definition under the bound is accepted; the blocks, which carry
        // no recursor record here, get past the kernel to the comparison.
        for (what, near) in records(10) {
            let outcome = replayer_with(&prelude).replay(&near).outcome;
            let fine = match &outcome {
                ReplayOutcome::Checked => what == "a definition",
                ReplayOutcome::Rejected { reason } => {
                    what != "a definition"
                        && (reason.contains("not the constant Lean's kernel makes")
                            || reason.contains("has no record of"))
                }
                ReplayOutcome::Unsupported { .. } => false,
            };
            assert!(fine, "{op} {a} 10, {what}: {outcome:?}");
        }
        for (what, far) in records(by) {
            let limit = ReplayOutcome::Unsupported {
                feature: REDUCTION_LIMIT,
            };
            for fuel in [None, Some(u64::MAX / 2)] {
                let mut r = replayer_with(&prelude);
                r.set_per_decl_fuel(fuel);
                let by_replayer = r.replay(&far).outcome;
                // The limit is this record's, not the next one's.
                let bad = definition("bad", cnst("N"), cnst("Nat.zero"));
                assert!(r.replay(&bad).outcome.is_rejected());
                disarm();
                let mut env = replayer_with(&prelude).into_env();
                let by_replay_decl = replay_decl(&mut env, &far).outcome;
                let next = replay_decl(&mut env, &bad).outcome;
                assert!(next.is_rejected(), "{next:?}");
                for got in [by_replayer, by_replay_decl] {
                    if got != limit {
                        let got: String = format!("{got:?}").chars().take(120).collect();
                        faults.push(format!("{op} {a} {by}, {what}: {got}"));
                    }
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The limit counts when a record fails, not when it is accepted: two stuck
/// operations are the same when their arguments are.
#[test]
fn a_literal_too_large_does_not_refuse_an_acceptance() {
    let mut prelude = literal_prelude();
    let op = arrow("a", cnst("Nat"), arrow("b", cnst("Nat"), cnst("Nat")));
    let number = |v| Expr::Lit(Literal::nat(v));
    let sum = app(app(cnst("Nat.add"), number(9_999_999)), number(10_000_001));
    let t_of = |by: Expr| app(cnst("T"), app(app(cnst("Nat.shiftLeft"), number(1)), by));
    prelude.extend([
        axiom("Nat.add", vec![], op),
        axiom("T", vec![], arrow("k", cnst("Nat"), type0())),
        axiom("t", vec![], t_of(sum)),
    ]);
    let mut r = replayer_with(&prelude);
    let d = definition("d", t_of(number(20_000_000)), cnst("t"));
    let outcome = r.replay(&d).outcome;
    assert!(fuel::literal_size_limit_hit(), "the shift was not tried");
    assert!(outcome.is_checked(), "{outcome:?}");
}

/// `limit_reached` names the limit a check had reached, and nothing after a
/// check that met none.
#[test]
fn limit_reached_reads_the_latches() {
    disarm();
    assert_eq!(limit_reached(), None);
    fuel::note_reduction_limit();
    assert_eq!(limit_reached(), Some(REDUCTION_LIMIT));
    fuel::set_budget(Some(1));
    fuel::charge(1);
    assert_eq!(limit_reached(), Some(RESOURCE_LIMIT));
    disarm();
    assert_eq!(limit_reached(), None);
}
