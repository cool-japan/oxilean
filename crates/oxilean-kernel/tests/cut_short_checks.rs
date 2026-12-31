//! A check that a limit cut short is never an acceptance.
//!
//! The kernel has budgets a caller arms (fuel, a wall-clock deadline, a limit
//! on the depth of terms) and limits of its reducer (a cap on the length of a
//! head-reduction chain, limits on nesting). Where one of them fires, a
//! function answers without having decided. Held here, over the entry points
//! that accept a declaration:
//!
//! * a question whose "no" GRANTS something is never answered "no" on a cut
//!   answer: `h.0` out of a proof `h` is refused wherever the deadline expires,
//!   and a constructor field whose type could not be reduced is not taken for a
//!   non-recursive one;
//! * conversely, whenever an entry point accepts, no budget is spent and what
//!   it accepted is what it accepts without a budget (`every_acceptance_*`):
//!   the fuel budget is swept over every value up to the cost of the check,
//!   and the deadline is made to expire at every one of the first 1,024
//!   questions.
//!
//! The deadline is driven through the public interface alone: it is armed at
//! zero, and the kernel reads the clock at every 1,024th question, so asking
//! `deadline::is_expired` `k` times first makes it expire `1024 - k`
//! questions into the check.

use std::time::Duration;

use oxilean_kernel::declaration::{
    AxiomVal, ConstantInfo, ConstantVal, ConstructorVal, DefinitionSafety, DefinitionVal,
    InductiveVal, RecursorVal,
};
use oxilean_kernel::expr_util::replace_expr;
use oxilean_kernel::{
    add_derived_family, check_and_derive_family, check_and_derive_family_nested,
    check_constant_info, check_constant_infos_atomic, check_declaration, deadline, fuel,
    init_builtin_env, restore_nested, verify_nested_bundle, BinderInfo, Declaration, Environment,
    Expr, InductiveSpec, KernelError, Level, Literal, Name, Node, ReducibilityHint,
};

// ---------------------------------------------------------------------------
// Terms and declarations
// ---------------------------------------------------------------------------

/// How many questions pass between two readings of the clock.
const TICKS: u32 = 1024;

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

fn one() -> Level {
    Level::succ(Level::zero())
}

fn type0() -> Expr {
    Expr::Sort(one())
}

fn common(name: &str, ty: Expr) -> ConstantVal {
    ConstantVal {
        name: n(name),
        level_params: vec![],
        ty,
    }
}

fn axiom(name: &str, ty: Expr) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: common(name, ty),
        is_unsafe: false,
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

/// Disarm every budget of this thread.
fn disarm() {
    fuel::set_budget(None);
    deadline::set_deadline(None);
}

/// Arm a deadline that has passed already and that the kernel observes
/// `TICKS - asked` questions from now.
fn arm_expired_deadline(asked: u32) {
    fuel::set_budget(None);
    deadline::set_deadline(Some(Duration::ZERO));
    for _ in 0..asked {
        let _ = deadline::is_expired();
    }
}

// ---------------------------------------------------------------------------
// Data out of a proof
// ---------------------------------------------------------------------------

/// `N : Type`, and the structure `S : Sort level` with the data field
/// `S.mk : N → S`; `level` is `0` for every assignment, and not written `0`.
fn env_with_a_proof_of_data(level: Level) -> Environment {
    let mut env = Environment::new();
    for ci in [
        axiom("N", type0()),
        ConstantInfo::Inductive(InductiveVal {
            common: common("S", Expr::Sort(level)),
            num_params: 0,
            num_indices: 0,
            all: vec![n("S")],
            ctors: vec![n("S.mk")],
            num_nested: 0,
            is_rec: false,
            is_unsafe: false,
            is_reflexive: false,
            is_prop: true,
        }),
        ConstantInfo::Constructor(ConstructorVal {
            common: common("S.mk", pi("x", cnst("N"), cnst("S"))),
            induct: n("S"),
            cidx: 0,
            num_params: 0,
            num_fields: 1,
            is_unsafe: false,
        }),
    ] {
        env.add_constant(ci).unwrap_or_else(|e| panic!("env: {e}"));
    }
    env
}

/// `imax 1 0`.
fn imax_one_zero() -> Level {
    Level::imax(one(), Level::zero())
}

/// `f : S → N := fun h => h.0`: the witness read out of a proof. With proof
/// irrelevance it makes any two elements of `N` equal.
fn data_out_of_a_proof() -> ConstantInfo {
    definition(
        "f",
        pi("h", cnst("S"), cnst("N")),
        lam(
            "h",
            cnst("S"),
            Expr::Proj(n("S"), 0, Node::new(Expr::BVar(0))),
        ),
    )
}

fn assert_refused_for_its_projection(verdict: Result<(), KernelError>) {
    match verdict {
        Err(KernelError::Other(msg)) => assert!(
            msg.contains("data cannot be projected out of a proof"),
            "{msg}"
        ),
        other => panic!("not refused for its projection: {other:?}"),
    }
}

#[test]
fn data_out_of_a_proof_is_refused_without_a_deadline() {
    disarm();
    let mut env = env_with_a_proof_of_data(imax_one_zero());
    assert_refused_for_its_projection(check_constant_info(&mut env, data_out_of_a_proof()));
    assert!(!env.contains(&n("f")));
}

/// Wherever the deadline expires, the declaration is not accepted.
#[test]
fn data_out_of_a_proof_is_never_accepted_under_a_deadline() {
    let base = env_with_a_proof_of_data(imax_one_zero());
    let mut accepted = Vec::new();
    for asked in 0..TICKS {
        let mut env = base.clone();
        arm_expired_deadline(asked);
        let verdict = check_constant_info(&mut env, data_out_of_a_proof());
        let expired = deadline::was_expired();
        disarm();
        if verdict.is_ok() || env.contains(&n("f")) {
            accepted.push((TICKS - asked, expired));
        }
    }
    assert!(
        accepted.is_empty(),
        "`f : S → N := fun h => h.0` was added to the environment at {} of {TICKS} points of \
         expiry (questions into the check, whether the expiry was seen): {accepted:?}",
        accepted.len()
    );
}

/// Run `f` on a thread of its own and wait a minute for its answer.
fn within_a_minute<T: Send + 'static>(what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (send, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(f());
    });
    answer
        .recv_timeout(Duration::from_secs(60))
        .unwrap_or_else(|e| panic!("{what}: no answer within a minute ({e})"))
}

/// The question "is `S` a proposition?" is answered in the number of the
/// distinct parts of the level, not of its paths: with a tower of 64 shared
/// `max x x` over `0` (2^64 paths) the projection is refused, and refused for
/// what it is. No limit ends this question, so it has to end by itself.
#[test]
fn data_out_of_a_proof_over_a_shared_tower_is_refused() {
    let refusal = within_a_minute("fun (h : S) => h.0", || {
        let tower = (0..64).fold(Level::zero(), |x, _| Level::max(x.clone(), x));
        let mut env = env_with_a_proof_of_data(tower);
        check_constant_info(&mut env, data_out_of_a_proof())
            .map_err(|e| format!("{e:?}"))
            .err()
    });
    let refusal = refusal.unwrap_or_else(|| panic!("accepted"));
    assert!(
        refusal.contains("data cannot be projected out of a proof"),
        "{refusal}"
    );
}

/// The same level under a short deadline: the question then outlasts the
/// deadline by itself, wherever the check stands. (With a longer tower than
/// any deadline there is no counting of questions behind an acceptance.)
#[test]
fn data_out_of_a_proof_over_a_shared_tower_is_refused_under_a_deadline() {
    let accepted = within_a_minute("fun (h : S) => h.0, 50 ms", || {
        let tower = (0..64).fold(Level::zero(), |x, _| Level::max(x.clone(), x));
        let mut env = env_with_a_proof_of_data(tower);
        fuel::set_budget(None);
        deadline::set_deadline(Some(Duration::from_millis(50)));
        let verdict = check_constant_info(&mut env, data_out_of_a_proof());
        disarm();
        verdict.is_ok() || env.contains(&n("f"))
    });
    assert!(!accepted, "the witness was read out of a proof");
}

// ---------------------------------------------------------------------------
// A recursive field whose type is not reduced to the end
// ---------------------------------------------------------------------------

/// `Nat.rec (fun _ => Type) I (fun _ ih => ih) n : Type`, which reduces to
/// `I` in one head-reduction chain of a few steps per unit of `n`.
fn far_i(steps: u64) -> Expr {
    app(
        // The builtin environment writes the name as one component.
        Expr::Const(Name::str("Nat.rec"), vec![Level::succ(one())]),
        &[
            lam("_", cnst("Nat"), type0()),
            cnst("I"),
            lam("n", cnst("Nat"), lam("ih", type0(), Expr::BVar(0))),
            Expr::Lit(Literal::nat(steps)),
        ],
    )
}

/// `inductive I : Type | mk : F steps → I`, with `F steps` reducing to `I`.
fn far_recursive_spec(steps: u64) -> InductiveSpec {
    InductiveSpec::new(
        n("I"),
        type0(),
        vec![(n("I.mk"), pi("x", far_i(steps), cnst("I")))],
    )
}

/// The number of binders of the minor premise of `I.mk` in `I.rec`: the field,
/// and its induction hypothesis when it has one.
fn minor_binders(made: &[ConstantInfo]) -> usize {
    let rec = made
        .iter()
        .find(|c| matches!(c, ConstantInfo::Recursor(_)))
        .unwrap_or_else(|| panic!("no recursor"));
    let Expr::Pi(_, _, _motive, rest) = rec.ty() else {
        panic!("I.rec: {}", rec.ty());
    };
    let Expr::Pi(_, _, minor, _) = &**rest else {
        panic!("I.rec: {}", rec.ty());
    };
    let (mut count, mut t): (usize, &Expr) = (0, minor);
    while let Expr::Pi(_, _, _, body) = t {
        count += 1;
        t = body;
    }
    count
}

/// A field whose type stands stuck at the reducer's own cap on the length of
/// a chain (10,000 steps) is not taken for one that is not recursive. The cap
/// spends no budget, so the last question of a check does not see it: the
/// positivity check, which asks the same question first, refuses the field.
#[test]
fn a_field_cut_at_the_chain_cap_is_not_taken_for_a_plain_one() {
    disarm();
    let mut env = Environment::new();
    init_builtin_env(&mut env).unwrap_or_else(|e| panic!("builtin env: {e:?}"));
    // Under the cap: recursive, with its induction hypothesis.
    fuel::set_budget(None);
    let near = check_and_derive_family(&env, &[], 0, &[far_recursive_spec(1_000)])
        .unwrap_or_else(|e| panic!("under the cap: {e:?}"))
        .into_constant_infos();
    assert_eq!(minor_binders(&near), 2);
    assert!(!fuel::reduction_limit_hit());

    fuel::set_budget(None);
    let far = check_and_derive_family(&env, &[], 0, &[far_recursive_spec(20_000)]);
    let cut = fuel::reduction_limit_hit();
    disarm();
    match far {
        Ok(made) => panic!(
            "accepted, with {} binder(s) in the minor premise of the recursive constructor (2 \
             with the induction hypothesis)",
            minor_binders(&made.into_constant_infos())
        ),
        Err(e) => assert!(cut, "the limit that cut the answer is recorded: {e:?}"),
    }
}

// ---------------------------------------------------------------------------
// The converse: what is accepted was decided within the budget
// ---------------------------------------------------------------------------

/// What an entry point accepted: the constants, by their printed form.
type Accepted = Result<Vec<String>, KernelError>;

fn shown(cis: &[ConstantInfo]) -> Vec<String> {
    cis.iter().map(|c| format!("{c:?}")).collect()
}

/// `run` under every fuel budget up to its cost and one more, and under a
/// deadline that expires at every one of `TICKS` points. Wherever it accepts:
/// the budget is not spent, the deadline was not seen expired — and, a
/// deadline of zero having passed before the first question, it does not
/// accept under one at all — and the result is that of a run without a budget.
fn assert_every_acceptance_is_whole(what: &str, run: impl Fn() -> Accepted) {
    disarm();
    let whole = run().unwrap_or_else(|e| panic!("{what}, no budget: {e:?}"));
    let cost = fuel::used();
    assert!(cost > 0, "{what} charges nothing");
    let mut faults: Vec<String> = Vec::new();
    let mut accepted = 0;
    for budget in 1..=cost + 1 {
        fuel::set_budget(Some(budget));
        let verdict = run();
        let used = fuel::used();
        disarm();
        if let Ok(got) = verdict {
            accepted += 1;
            if used >= budget {
                faults.push(format!("fuel {budget}: accepted with {used} units used"));
            }
            if got != whole {
                faults.push(format!("fuel {budget}: accepted something else"));
            }
        }
    }
    assert!(accepted > 0, "{what}: never accepted under a budget");
    let (mut seen, mut unseen) = (Vec::new(), 0);
    for asked in 0..TICKS {
        arm_expired_deadline(asked);
        let verdict = run();
        let expired = deadline::was_expired();
        disarm();
        if let Ok(got) = verdict {
            if expired {
                seen.push(TICKS - asked);
            } else {
                unseen += 1;
            }
            if got != whole {
                faults.push(format!(
                    "deadline at question {}: accepted something else",
                    TICKS - asked
                ));
            }
        }
    }
    if !seen.is_empty() {
        faults.push(format!(
            "deadline seen expired at question {seen:?} and accepted"
        ));
    }
    if unseen > 0 {
        faults.push(format!(
            "deadline passed and never looked at: accepted at {unseen} of {TICKS} points"
        ));
    }
    let all = faults.len();
    faults.truncate(20);
    assert!(
        faults.is_empty(),
        "{what} (cost {cost}): {all} faults, the first {}:\n  {}",
        faults.len(),
        faults.join("\n  ")
    );
}

fn nat_env() -> Environment {
    let mut env = Environment::new();
    env.add_constant(axiom("N", type0()))
        .unwrap_or_else(|e| panic!("env: {e}"));
    env
}

/// `id : N → N := fun x => x`: the inferred type is the declared one as
/// written, so the last question is answered by looking at the two terms.
fn identity() -> ConstantInfo {
    definition(
        "id",
        pi("x", cnst("N"), cnst("N")),
        lam("x", cnst("N"), Expr::BVar(0)),
    )
}

#[test]
fn every_acceptance_of_check_constant_info_is_whole() {
    assert_every_acceptance_is_whole("check_constant_info, a definition", || {
        let mut env = nat_env();
        check_constant_info(&mut env, identity())
            .map(|()| vec![format!("{:?}", env.find(&n("id")))])
    });
    assert_every_acceptance_is_whole("check_constant_info, an axiom", || {
        let mut env = nat_env();
        check_constant_info(&mut env, axiom("a", pi("x", cnst("N"), cnst("N"))))
            .map(|()| vec![format!("{:?}", env.find(&n("a")))])
    });
}

#[test]
fn every_acceptance_of_check_declaration_is_whole() {
    assert_every_acceptance_is_whole("check_declaration", || {
        let mut env = nat_env();
        let ConstantInfo::Definition(d) = identity() else {
            panic!("a definition");
        };
        check_declaration(
            &mut env,
            Declaration::Definition {
                name: d.common.name,
                univ_params: vec![],
                ty: d.common.ty,
                val: d.value,
                hint: d.hints,
            },
        )
        .map(|()| vec![format!("{:?}", env.find(&n("id")))])
    });
}

/// `inductive B : Type | leaf : B | node : (N → B) → B`.
fn plain_spec() -> InductiveSpec {
    InductiveSpec::new(
        n("B"),
        type0(),
        vec![
            (n("B.leaf"), cnst("B")),
            (
                n("B.node"),
                pi("f", pi("i", cnst("N"), cnst("B")), cnst("B")),
            ),
        ],
    )
}

fn plain_family() -> Vec<ConstantInfo> {
    disarm();
    check_and_derive_family(&nat_env(), &[], 0, &[plain_spec()])
        .unwrap_or_else(|e| panic!("derive: {e:?}"))
        .into_constant_infos()
}

#[test]
fn every_acceptance_of_the_family_derivation_is_whole() {
    let env = nat_env();
    assert_every_acceptance_is_whole("check_and_derive_family", || {
        check_and_derive_family(&env, &[], 0, &[plain_spec()])
            .map(|f| shown(&f.into_constant_infos()))
    });
}

#[test]
fn every_acceptance_of_a_group_is_whole() {
    let cis = plain_family();
    let names: Vec<Name> = cis.iter().map(|c| c.name().clone()).collect();
    let installed = |env: &Environment| -> Vec<String> {
        names.iter().map(|m| format!("{:?}", env.find(m))).collect()
    };
    assert_every_acceptance_is_whole("check_constant_infos_atomic", || {
        let mut env = nat_env();
        check_constant_infos_atomic(&mut env, cis.clone()).map(|()| installed(&env))
    });
}

/// The guarded install does no work that charges; the budget that is spent
/// when it is called is what it must refuse.
#[test]
fn a_derived_family_is_not_installed_on_a_spent_budget() {
    let cis = plain_family();
    let names: Vec<Name> = cis.iter().map(|c| c.name().clone()).collect();
    let mut env = nat_env();
    let handed = cis.clone();
    fuel::set_budget(Some(1));
    fuel::charge(1);
    let refused = add_derived_family(&mut env, handed);
    disarm();
    assert!(refused.is_err(), "installed with the budget spent");
    assert!(names.iter().all(|m| !env.contains(m)));
    if let Err(e) = add_derived_family(&mut env, cis) {
        panic!("not installed without a budget: {e:?}");
    }
}

/// The group asks once more after its members, for a deadline that passes
/// during the guard. A group without members leaves that question alone.
#[test]
fn a_group_asks_for_the_budget_after_its_members() {
    disarm();
    let mut env = nat_env();
    fuel::set_budget(Some(1));
    fuel::charge(1);
    let spent = check_constant_infos_atomic(&mut env, vec![]);
    disarm();
    assert!(spent.is_err(), "the group's own last question");
    assert!(check_constant_infos_atomic(&mut env, vec![]).is_ok());
}

/// The members of a family one by one, against the environment that holds the
/// ones before.
#[test]
fn every_acceptance_of_a_member_is_whole() {
    let mut env = nat_env();
    for ci in plain_family() {
        let name = ci.name().clone();
        assert_every_acceptance_is_whole(&format!("check_constant_info of {name}"), || {
            let mut env = env.clone();
            check_constant_info(&mut env, ci.clone())
                .map(|()| vec![format!("{:?}", env.find(&name))])
        });
        env.add_constant(ci).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// A nested block held against its recursor records: `inductive O (a : Type) :
/// Type | some : a → O a` and `inductive T : Type | node : O T → T`.
#[test]
fn every_acceptance_of_a_verified_nested_bundle_is_whole() {
    disarm();
    let mut env = Environment::new();
    let o = InductiveSpec::new(
        n("O"),
        pi("a", type0(), type0()),
        vec![(
            n("O.some"),
            pi(
                "a",
                type0(),
                pi("x", Expr::BVar(0), app(cnst("O"), &[Expr::BVar(1)])),
            ),
        )],
    );
    let made = check_and_derive_family(&env, &[], 1, &[o]).unwrap_or_else(|e| panic!("O: {e:?}"));
    for ci in made.into_constant_infos() {
        env.add_constant(ci).unwrap_or_else(|e| panic!("{e}"));
    }
    let t = [InductiveSpec::new(
        n("T"),
        type0(),
        vec![(
            n("T.node"),
            pi("x", app(cnst("O"), &[cnst("T")]), cnst("T")),
        )],
    )];
    let (raw, expanded) =
        check_and_derive_family_nested(&env, &[], 0, &t).unwrap_or_else(|e| panic!("T: {e:?}"));
    let expanded = expanded.unwrap_or_else(|| panic!("T is nested"));
    let mut recs: Vec<RecursorVal> = restore_nested(raw, &expanded)
        .recursors
        .into_iter()
        .filter_map(|ci| match ci {
            ConstantInfo::Recursor(r) => Some(r),
            _ => None,
        })
        .collect();
    // Under the names Lean gives them: `T.rec`, `T.rec_1`.
    let names: Vec<(Name, Name)> = recs
        .iter()
        .zip(["rec", "rec_1"])
        .map(|(r, lean)| (r.common.name.clone(), Name::mk_str(n("T"), lean)))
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
    for (r, (_, lean)) in recs.iter_mut().zip(&names) {
        r.common.name = lean.clone();
        r.common.ty = renamed(&r.common.ty);
        for rule in &mut r.rules {
            rule.rhs = renamed(&rule.rhs);
        }
    }
    assert_every_acceptance_is_whole("verify_nested_bundle", || {
        verify_nested_bundle(&env, &[], 0, &t, &recs).map(|f| shown(&f.into_constant_infos()))
    });
}
