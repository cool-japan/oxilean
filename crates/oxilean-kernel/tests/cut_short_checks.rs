//! A check that a limit cut short is never an acceptance.
//!
//! The kernel has budgets a caller arms (fuel, a wall-clock deadline, a limit
//! on the depth of terms) and limits of its reducer (a cap on the length of a
//! head-reduction chain, limits on nesting). Where one of them fires, a
//! function answers without having decided. Held here, over the entry points
//! that accept a declaration:
//!
//! * a question whose "no" GRANTS something is never answered "no" on a cut
//!   answer: `h.0` out of a proof `h` is refused wherever the deadline expires
//!   (`f1_*`), and a constructor field whose type could not be reduced is not
//!   taken for a non-recursive one (`f2_*`), whichever limit stopped the
//!   reduction;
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

use oxilean_kernel::check::check;
use oxilean_kernel::declaration::{
    AxiomVal, ConstantInfo, ConstantVal, ConstructorVal, DefinitionSafety, DefinitionVal,
    InductiveVal, RecursorVal, TheoremVal,
};
use oxilean_kernel::env::quot_lean::quot_constants;
use oxilean_kernel::expr_util::replace_expr;
use oxilean_kernel::inductive::lean::{add_inductive, Constructor, InductiveDecl, InductiveType};
use oxilean_kernel::{
    add_derived_family, check_and_derive_family, check_and_derive_family_nested,
    check_constant_info, check_constant_infos_atomic, check_declaration, deadline, fuel,
    init_builtin_env, restore_nested, verify_nested_bundle, BinderInfo, Declaration, Environment,
    Expr, InductiveSpec, KernelEnvMut, KernelError, Level, Literal, Name, Node, ReducibilityHint,
    TypeChecker,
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

fn block(ty_name: &str, nparams: u64, ty: Expr, ctors: &[(&str, Expr)]) -> InductiveDecl {
    InductiveDecl {
        lparams: vec![],
        nparams,
        types: vec![InductiveType {
            name: n(ty_name),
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
    }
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
// F-1: data out of a proof
// ---------------------------------------------------------------------------

/// `N : Type`, and the structure `S : Sort (imax 1 0)` — a proposition whose
/// level is not the literal `0` — with the data field `S.mk : N → S`.
fn env_with_a_proof_of_data() -> Environment {
    env_with_a_proof_of_data_at(Level::imax(one(), Level::zero()))
}

/// The same with `S : Sort level`; `level` is `0` for every assignment, and not
/// written `0`.
fn env_with_a_proof_of_data_at(level: Level) -> Environment {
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

#[test]
fn f1_data_out_of_a_proof_is_refused_without_a_deadline() {
    disarm();
    let mut env = env_with_a_proof_of_data();
    match check_constant_info(&mut env, data_out_of_a_proof()) {
        Err(KernelError::Other(msg)) => assert!(
            msg.contains("data cannot be projected out of a proof"),
            "{msg}"
        ),
        other => panic!("not refused for its projection: {other:?}"),
    }
    assert!(!env.contains(&n("f")));
}

/// Wherever the deadline expires, the declaration is not accepted.
#[test]
fn f1_data_out_of_a_proof_is_never_accepted_under_a_deadline() {
    let mut accepted = Vec::new();
    for asked in 0..TICKS {
        let mut env = env_with_a_proof_of_data();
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

// ---------------------------------------------------------------------------
// F-2: a recursive field that was not recognised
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
fn far_recursive_block(steps: u64, is_unsafe: bool) -> InductiveDecl {
    let mut decl = block(
        "I",
        0,
        type0(),
        &[("I.mk", pi("x", far_i(steps), cnst("I")))],
    );
    decl.is_unsafe = is_unsafe;
    decl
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

fn builtin_env() -> Environment {
    let mut env = Environment::new();
    init_builtin_env(&mut env).unwrap_or_else(|e| panic!("builtin env: {e:?}"));
    env
}

#[test]
fn f2_a_field_cut_at_the_chain_cap_is_not_taken_for_a_plain_one() {
    disarm();
    let env = builtin_env();
    // Under the cap: recursive, with its induction hypothesis.
    fuel::set_budget(None);
    let near = add_inductive(&env, &far_recursive_block(1_000, true))
        .unwrap_or_else(|e| panic!("under the cap: {e:?}"));
    assert_eq!(minor_binders(near.constants()), 2);
    assert!(!fuel::reduction_limit_hit());

    // Over the cap (10,000 steps), in an unsafe block, which no positivity
    // check protects.
    fuel::set_budget(None);
    let far = add_inductive(&env, &far_recursive_block(20_000, true));
    let cut = fuel::reduction_limit_hit();
    disarm();
    match far {
        Ok(made) => panic!(
            "accepted, with {} binder(s) in the minor premise of the recursive constructor (2 \
             with the induction hypothesis); I.rec : {}",
            minor_binders(made.constants()),
            made.constants()
                .iter()
                .find(|c| *c.name() == Name::mk_str(n("I"), "rec"))
                .map(|c| c.ty().to_string())
                .unwrap_or_default()
        ),
        Err(e) => assert!(cut, "the limit that cut the answer is recorded: {e:?}"),
    }
}

/// [`far_recursive_block`], for the derivation of the builtin environment and the
/// elaborator.
fn far_recursive_spec(steps: u64) -> InductiveSpec {
    InductiveSpec::new(
        n("I"),
        type0(),
        vec![(n("I.mk"), pi("x", far_i(steps), cnst("I")))],
    )
}

/// A field whose type stands stuck at the reducer's own cap on the length of
/// a chain (10,000 steps) is not taken for one that is not recursive. The cap
/// spends no budget, so the last question of a check does not see it: the
/// positivity check, which asks the same question first, refuses the field.
#[test]
fn a_field_cut_at_the_chain_cap_is_not_taken_for_a_plain_one() {
    disarm();
    let env = builtin_env();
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

/// The same field in a safe block is refused by the positivity check.
#[test]
fn f2_the_same_field_in_a_safe_block_is_refused() {
    disarm();
    let env = builtin_env();
    fuel::set_budget(None);
    let made = add_inductive(&env, &far_recursive_block(20_000, false));
    let cut = fuel::reduction_limit_hit();
    disarm();
    assert!(made.is_err() && cut, "{made:?}");
}

/// A field whose type is a recursion over a literal operation the kernel
/// does not compute (the result has more than 2^24 bits) is not taken for a
/// plain one either: `Nat.rec (fun _ => Type) Nat (fun _ _ => I) (op a b)` is
/// `I`, and stands stuck at `op a b`.
#[test]
fn f2_a_field_stuck_at_the_size_guard_is_not_taken_for_a_plain_one() {
    disarm();
    let env = builtin_env();
    let stuck_at = |op: &str, a: u64, b: u64| {
        let number = |v| Expr::Lit(Literal::nat(v));
        let field = app(
            Expr::Const(Name::str("Nat.rec"), vec![Level::succ(one())]),
            &[
                lam("_", cnst("Nat"), type0()),
                cnst("Nat"),
                lam("n", cnst("Nat"), lam("ih", type0(), cnst("I"))),
                app(Expr::Const(Name::str(op), vec![]), &[number(a), number(b)]),
            ],
        );
        let mut decl = block("I", 0, type0(), &[("I.mk", pi("x", field, cnst("I")))]);
        decl.is_unsafe = true;
        decl
    };
    let mut taken = Vec::new();
    for (op, a) in [("Nat.pow", 2), ("Nat.shiftLeft", 1)] {
        fuel::set_budget(None);
        let near = add_inductive(&env, &stuck_at(op, a, 10))
            .unwrap_or_else(|e| panic!("{op} {a} 10: {e:?}"));
        assert_eq!(minor_binders(near.constants()), 2, "{op} {a} 10");
        assert!(!fuel::literal_size_limit_hit());

        fuel::set_budget(None);
        let far = add_inductive(&env, &stuck_at(op, a, 20_000_000));
        let cut = fuel::literal_size_limit_hit();
        disarm();
        match far {
            Ok(made) => taken.push((op, minor_binders(made.constants()))),
            Err(e) => assert!(cut, "the limit that cut the answer is recorded: {e:?}"),
        }
    }
    assert!(
        taken.is_empty(),
        "accepted, with so many binders in the minor premise (2 with the induction hypothesis): \
         {taken:?}"
    );
}

/// The same field after the kernel has reduced its type for another purpose:
/// the constructor's second field is typed by comparing the type of the first
/// with another spelling of it (`op a (b + b)`), and that comes before the
/// question. A stuck term remembered from there would not say why it is stuck.
#[test]
fn f2_a_field_reduced_before_the_question_is_not_taken_for_a_plain_one() {
    disarm();
    let env = builtin_env();
    let number = |v| Expr::Lit(Literal::nat(v));
    let binop = |op: &str, a: Expr, b: Expr| app(Expr::Const(Name::str(op), vec![]), &[a, b]);
    let recursion = |major: Expr| {
        app(
            Expr::Const(Name::str("Nat.rec"), vec![Level::succ(one())]),
            &[
                lam("_", cnst("Nat"), type0()),
                cnst("Nat"),
                lam("n", cnst("Nat"), lam("ih", type0(), cnst("I"))),
                major,
            ],
        )
    };
    // I.mk : (x : F) -> (y : (fun (_ : F') => Nat) x) -> I
    let compared = |op: &str, a: u64, half: u64| {
        let written = recursion(binop(op, number(a), number(2 * half)));
        let other = recursion(binop(
            op,
            number(a),
            binop("Nat.add", number(half), number(half)),
        ));
        let second = app(lam("_", other, cnst("Nat")), &[Expr::BVar(0)]);
        let ctor = pi("x", written, pi("y", second, cnst("I")));
        let mut decl = block("I", 0, type0(), &[("I.mk", ctor)]);
        decl.is_unsafe = true;
        decl
    };
    for (op, a) in [("Nat.pow", 2), ("Nat.shiftLeft", 1)] {
        fuel::set_budget(None);
        let near = add_inductive(&env, &compared(op, a, 5))
            .unwrap_or_else(|e| panic!("{op} {a} (5 + 5): {e:?}"));
        assert_eq!(minor_binders(near.constants()), 3, "{op} {a} (5 + 5)");

        fuel::set_budget(None);
        let far = add_inductive(&env, &compared(op, a, 10_000_000));
        let cut = fuel::literal_size_limit_hit();
        disarm();
        let refusal = far
            .map(|_| ())
            .expect_err("whether x is recursive cannot be told");
        let text = format!("{refusal:?}");
        assert!(
            cut && text.contains("cannot tell whether a field"),
            "{text}"
        );
    }
}

/// The question "is this field recursive" looks at the cuts of its own
/// reductions only, and it does not forget the ones before it: a failure
/// after them is still a resource limit. The cut before is recorded by hand:
/// one the kernel makes while it types a field is made again when it types
/// the recursor, after the question, and would hide a forgotten one.
#[test]
fn f2_a_cut_before_the_question_stays_recorded() {
    disarm();
    let env = nat_env();
    let alone = add_inductive(&env, &plain_block()).map(|c| shown(c.constants()));
    let none = fuel::reduction_limit_hit();
    fuel::note_reduction_limit();
    let after = add_inductive(&env, &plain_block()).map(|c| shown(c.constants()));
    let kept = fuel::reduction_limit_hit();
    disarm();
    assert!(alone.is_ok() && !none, "the block itself meets no limit");
    assert_eq!(
        after.ok(),
        alone.ok(),
        "a cut before it does not matter to it"
    );
    assert!(kept, "the cut before the question is forgotten");
}

// ---------------------------------------------------------------------------
// "Is this sort Prop?" on a level that shares its parts
// ---------------------------------------------------------------------------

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
        let mut env = env_with_a_proof_of_data_at(tower);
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
        let mut env = env_with_a_proof_of_data_at(tower);
        fuel::set_budget(None);
        deadline::set_deadline(Some(Duration::from_millis(50)));
        let verdict = check_constant_info(&mut env, data_out_of_a_proof());
        disarm();
        verdict.is_ok() || env.contains(&n("f"))
    });
    assert!(!accepted, "the witness was read out of a proof");
}

/// `P : Sort t` with `t` a tower of 64 shared `max x x` over `0` (2^64
/// paths), and `p q : P`.
fn env_with_a_tower_proposition() -> Environment {
    let tower = (0..64).fold(Level::zero(), |x, _| Level::max(x.clone(), x));
    let mut env = Environment::new();
    for ci in [
        axiom("P", Expr::Sort(tower)),
        axiom("p", cnst("P")),
        axiom("q", cnst("P")),
    ] {
        env.add_constant(ci).unwrap_or_else(|e| panic!("env: {e}"));
    }
    env
}

/// The type of a theorem is found to be a proposition without walking the
/// paths of its level.
#[test]
fn a_theorem_over_a_shared_tower_is_checked() {
    let verdict = within_a_minute("theorem t : P := p", || {
        let theorem = ConstantInfo::Theorem(TheoremVal {
            common: common("t", cnst("P")),
            value: cnst("p"),
            all: vec![n("t")],
        });
        check(&env_with_a_tower_proposition(), theorem).map(|_| ())
    });
    assert!(verdict.is_ok(), "{verdict:?}");
}

/// Two proofs are found equal without walking the paths of the level of
/// their proposition.
#[test]
fn two_proofs_over_a_shared_tower_are_equal() {
    let equal = within_a_minute("p =?= q", || {
        let env = env_with_a_tower_proposition();
        TypeChecker::new(&env).is_def_eq(&cnst("p"), &cnst("q"))
    });
    assert!(equal, "proof irrelevance");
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
    assert!(
        faults.is_empty(),
        "{what} (cost {cost}):\n  {}",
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
fn every_acceptance_of_check_is_whole() {
    let env = nat_env();
    assert_every_acceptance_is_whole("check of a lambda", || {
        check(&env, identity()).map(|c| shown(c.constants()))
    });
    assert_every_acceptance_is_whole("check of an axiom", || {
        check(&env, axiom("a", pi("x", cnst("N"), cnst("N")))).map(|c| shown(c.constants()))
    });
}

#[test]
fn every_acceptance_of_check_constant_info_is_whole() {
    assert_every_acceptance_is_whole("check_constant_info", || {
        let mut env = nat_env();
        check_constant_info(&mut env, identity())
            .map(|()| vec![format!("{:?}", env.find(&n("id")))])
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
fn plain_block() -> InductiveDecl {
    block(
        "B",
        0,
        type0(),
        &[
            ("B.leaf", cnst("B")),
            ("B.node", pi("f", pi("i", cnst("N"), cnst("B")), cnst("B"))),
        ],
    )
}

#[test]
fn every_acceptance_of_add_inductive_is_whole() {
    let env = nat_env();
    assert_every_acceptance_is_whole("add_inductive, a plain block", || {
        add_inductive(&env, &plain_block()).map(|c| shown(c.constants()))
    });
}

#[test]
fn every_acceptance_of_a_nested_block_is_whole() {
    // inductive O (a : Type) : Type | some : a → O a, and
    // inductive T : Type | node : O T → T
    disarm();
    let mut env = Environment::new();
    let o = block(
        "O",
        1,
        pi("a", type0(), type0()),
        &[(
            "O.some",
            pi(
                "a",
                type0(),
                pi("x", Expr::BVar(0), app(cnst("O"), &[Expr::BVar(1)])),
            ),
        )],
    );
    let made = add_inductive(&env, &o).unwrap_or_else(|e| panic!("O: {e:?}"));
    env.add_checked(made).unwrap_or_else(|e| panic!("O: {e}"));
    let t = block(
        "T",
        0,
        type0(),
        &[("T.node", pi("x", app(cnst("O"), &[cnst("T")]), cnst("T")))],
    );
    let made = add_inductive(&env, &t).unwrap_or_else(|e| panic!("T: {e:?}"));
    assert_eq!(made.constants().len(), 4, "T, T.node, T.rec and T.rec_1");
    assert_every_acceptance_is_whole("add_inductive, a nested block", || {
        add_inductive(&env, &t).map(|c| shown(c.constants()))
    });
}

#[test]
fn every_acceptance_of_the_quotient_primitives_is_whole() {
    // inductive Eq.{u_1} {α : Sort u_1} (a : α) : α → Prop | refl : Eq a a
    disarm();
    let u1 = Level::param(n("u_1"));
    let implicit = |name: &str, dom: Expr, cod: Expr| {
        Expr::Pi(
            BinderInfo::Implicit,
            n(name),
            Node::new(dom),
            Node::new(cod),
        )
    };
    let mut eq = block(
        "Eq",
        2,
        implicit(
            "α",
            Expr::Sort(u1.clone()),
            pi(
                "a",
                Expr::BVar(0),
                pi("b", Expr::BVar(1), Expr::Sort(Level::zero())),
            ),
        ),
        &[(
            "Eq.refl",
            implicit(
                "α",
                Expr::Sort(u1.clone()),
                pi(
                    "a",
                    Expr::BVar(0),
                    app(
                        Expr::Const(n("Eq"), vec![u1.clone()]),
                        &[Expr::BVar(1), Expr::BVar(0), Expr::BVar(0)],
                    ),
                ),
            ),
        )],
    );
    eq.lparams = vec![n("u_1")];
    let mut env = Environment::new();
    let made = add_inductive(&env, &eq).unwrap_or_else(|e| panic!("Eq: {e:?}"));
    env.add_checked(made).unwrap_or_else(|e| panic!("Eq: {e}"));
    assert_every_acceptance_is_whole("quot_constants", || {
        quot_constants(&env).map(|c| shown(c.constants()))
    });
}

/// `B` again, for the derivation of the builtin environment and the
/// elaborator.
fn plain_spec() -> InductiveSpec {
    let decl = plain_block();
    let ty = &decl.types[0];
    InductiveSpec::new(
        ty.name.clone(),
        ty.ty.clone(),
        ty.ctors
            .iter()
            .map(|c| (c.name.clone(), c.ty.clone()))
            .collect(),
    )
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
    disarm();
    let cis = check_and_derive_family(&nat_env(), &[], 0, &[plain_spec()])
        .unwrap_or_else(|e| panic!("derive: {e:?}"))
        .into_constant_infos();
    let names: Vec<Name> = cis.iter().map(|c| c.name().clone()).collect();
    let installed = |env: &Environment| -> Vec<String> {
        names.iter().map(|m| format!("{:?}", env.find(m))).collect()
    };
    assert_every_acceptance_is_whole("check_constant_infos_atomic", || {
        let mut env = nat_env();
        check_constant_infos_atomic(&mut env, cis.clone()).map(|()| installed(&env))
    });
    // The guarded install does no work that charges; the budget that is spent
    // when it is called is what it must refuse.
    let mut env = nat_env();
    let handed = cis.clone();
    fuel::set_budget(Some(1));
    fuel::charge(1);
    let refused = add_derived_family(&mut env, handed);
    disarm();
    assert!(refused.is_err(), "installed with the budget spent");
    assert!(names.iter().all(|m| !env.contains(m)));
    if let Err(e) = add_derived_family(&mut env, cis) {
        panic!("installed without a budget: {e:?}");
    }
    // The group asks once more after its members, for a deadline that passes
    // during the guard. A group without members leaves that question alone.
    fuel::set_budget(Some(1));
    fuel::charge(1);
    let spent = check_constant_infos_atomic(&mut env, vec![]);
    disarm();
    assert!(spent.is_err(), "the group's own last question");
    assert!(check_constant_infos_atomic(&mut env, vec![]).is_ok());
}

/// The members of a family one by one, against the environment that holds the
/// ones before: the path of the builtin environment and the elaborator.
#[test]
fn every_acceptance_of_a_member_is_whole() {
    disarm();
    let mut env = nat_env();
    let cis = check_and_derive_family(&env, &[], 0, &[plain_spec()])
        .unwrap_or_else(|e| panic!("derive: {e:?}"))
        .into_constant_infos();
    for ci in cis {
        let name = ci.name().clone();
        assert_every_acceptance_is_whole(&format!("check_constant_info of {name}"), || {
            let mut env = env.clone();
            check_constant_info(&mut env, ci.clone())
                .map(|()| vec![format!("{:?}", env.find(&name))])
        });
        env.add_constant(ci).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// A nested block held against its recursor records, by the derivation that
/// serves the elaborator.
#[test]
fn every_acceptance_of_a_verified_nested_bundle_is_whole() {
    // O and T of `every_acceptance_of_a_nested_block_is_whole`.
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

/// A term over the depth limit spends the budget without one being armed, and
/// only `set_budget` clears that: a caller that sets the limit calls it
/// between declarations, as the documentation of `check` says.
#[cfg(feature = "term-depth")]
#[test]
fn a_term_over_the_depth_limit_refuses_until_the_budget_is_set_again() {
    let env = nat_env();
    let small = || axiom("small", cnst("N"));
    let deep = axiom(
        "deep",
        (0..64).fold(cnst("N"), |ty, _| pi("x", cnst("N"), ty)),
    );
    disarm();
    fuel::set_term_depth_limit(Some(32));
    let refused = check(&env, deep).is_err() && fuel::term_depth_limit_hit();
    let next = check(&env, small()).is_err() && fuel::is_spent();
    fuel::set_budget(None);
    let after = check(&env, small()).is_ok();
    fuel::set_term_depth_limit(None);
    assert!(refused, "a term over the limit is refused");
    assert!(next, "nothing is accepted while the latch is set");
    assert!(after, "set_budget clears it");
}
