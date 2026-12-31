//! The replay drivers and a check that a limit cut short: whatever limit
//! fires, and wherever, a declaration is reported `Checked` only when no
//! budget was spent on it, and a declaration that is not `Checked` leaves no
//! name in the environment. The kernel's side is in
//! `oxilean-kernel/tests/cut_short_checks.rs`.

use std::time::Duration;

use oxilean_export::{
    replay_decl, ExportDecl, InductiveBundle, ReplayOutcome, Replayer, NESTED_INDUCTIVES,
    RESOURCE_LIMIT,
};
use oxilean_kernel::expr_util::replace_expr;
use oxilean_kernel::{
    check_and_derive_family, check_and_derive_family_nested, check_constant_info,
    check_declaration, deadline, fuel, restore_nested, AxiomVal, BinderInfo, ConstantInfo,
    ConstantVal, Declaration, DefinitionSafety, DefinitionVal, DerivedFamily, Environment, Expr,
    InductiveSpec, Level, Name, Node, QuotVal, ReducibilityHint,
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

fn prop() -> Expr {
    Expr::Sort(Level::zero())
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

fn axiom(name: &str, ty: Expr) -> ExportDecl {
    ExportDecl::Axiom(AxiomVal {
        common: common(name, ty),
        is_unsafe: false,
    })
}

fn definition(name: &str, ty: Expr, value: Expr) -> DefinitionVal {
    DefinitionVal {
        common: common(name, ty),
        value,
        hints: ReducibilityHint::Abbrev,
        safety: DefinitionSafety::Safe,
        all: vec![n(name)],
    }
}

fn spec(name: &str, ty: Expr, ctors: Vec<(&str, Expr)>) -> InductiveSpec {
    InductiveSpec::new(
        n(name),
        ty,
        ctors.into_iter().map(|(c, t)| (n(c), t)).collect(),
    )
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

/// The records of a block of one type, as the kernel derives them over `env`.
fn bundle(env: &Environment, lparams: &[&str], nparams: u32, spec: InductiveSpec) -> ExportDecl {
    let lparams: Vec<Name> = lparams.iter().map(|p| n(p)).collect();
    let name = spec.name.clone();
    let made = check_and_derive_family(env, &lparams, nparams, &[spec])
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    ExportDecl::Inductive(records_of(made))
}

/// The same for a type nested through a container, its recursors under the
/// names Lean's kernel gives them (`T.rec`, `T.rec_1`, …).
fn nested_bundle(env: &Environment, spec: InductiveSpec) -> ExportDecl {
    let name = spec.name.clone();
    let (raw, expanded) = check_and_derive_family_nested(env, &[], 0, &[spec])
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let expanded = expanded.unwrap_or_else(|| panic!("{name} is nested"));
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
            (r.common.name.clone(), Name::mk_str(name.clone(), last))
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
    for (r, (_, lean)) in out.recs.iter_mut().zip(&names) {
        r.common.name = lean.clone();
        r.common.ty = renamed(&r.common.ty);
        for rule in &mut r.rules {
            rule.rhs = renamed(&rule.rhs);
        }
    }
    ExportDecl::Inductive(out)
}

/// `inductive Eq.{u} {α : Sort u} (a : α) : α → Prop | refl : Eq a a`.
fn eq_bundle() -> ExportDecl {
    let u = Level::param(n("u"));
    let sort = Expr::Sort(u.clone());
    let eq_of =
        |a: Expr, x: Expr, y: Expr| app(app(app(Expr::Const(n("Eq"), vec![u.clone()]), a), x), y);
    bundle(
        &Environment::new(),
        &["u"],
        2,
        spec(
            "Eq",
            pi(
                BinderInfo::Implicit,
                "α",
                sort.clone(),
                arrow("a", Expr::BVar(0), arrow("b", Expr::BVar(1), prop())),
            ),
            vec![(
                "Eq.refl",
                pi(
                    BinderInfo::Implicit,
                    "α",
                    sort.clone(),
                    arrow(
                        "a",
                        Expr::BVar(0),
                        eq_of(Expr::BVar(1), Expr::BVar(0), Expr::BVar(0)),
                    ),
                ),
            )],
        ),
    )
}

/// The four `quot` records, as the kernel makes the primitives.
fn quot_records() -> Vec<ExportDecl> {
    let mut env = replayer_with(&[eq_bundle()]).env().clone();
    env.add_quot().unwrap_or_else(|e| panic!("quot: {e}"));
    ["Quot", "Quot.mk", "Quot.lift", "Quot.ind"]
        .iter()
        .map(|name| match env.find(&n(name)) {
            Some(ConstantInfo::Quotient(q)) => ExportDecl::Quot(QuotVal {
                common: q.common.clone(),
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

/// Arm a deadline that has passed already and that the kernel observes
/// `TICKS - asked` questions from now.
fn arm_expired_deadline(asked: u32) {
    fuel::set_budget(None);
    deadline::set_deadline(Some(Duration::ZERO));
    for _ in 0..asked {
        let _ = deadline::is_expired();
    }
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
// Data out of a proof, through the drivers
// ---------------------------------------------------------------------------

/// `inductive W (p : Prop) : Prop | none : W p | some : p → W p`.
fn container(env: &Environment) -> ExportDecl {
    let w = |p: Expr| app(cnst("W"), p);
    bundle(
        env,
        &[],
        1,
        spec(
            "W",
            arrow("p", prop(), prop()),
            vec![
                ("W.none", arrow("p", prop(), w(Expr::BVar(0)))),
                (
                    "W.some",
                    arrow("p", prop(), arrow("h", Expr::BVar(0), w(Expr::BVar(1)))),
                ),
            ],
        ),
    )
}

/// `N : Type`, `W`, and `inductive S : Sort (imax 1 0) | mk : N → W S → S`: a
/// proposition with a data field, whose level is not written `0`. (Nested: the
/// other path takes the flag `isProp` for the way the level is written.)
fn proof_of_data() -> Vec<ExportDecl> {
    let nat = axiom("N", type0());
    let w = container(&Environment::new());
    let r = replayer_with(&[nat.clone(), w.clone()]);
    let level = Level::imax(Level::succ(Level::zero()), Level::zero());
    let s = nested_bundle(
        r.env(),
        spec(
            "S",
            Expr::Sort(level),
            vec![(
                "S.mk",
                arrow(
                    "x",
                    cnst("N"),
                    arrow("w", app(cnst("W"), cnst("S")), cnst("S")),
                ),
            )],
        ),
    );
    vec![nat, w, s]
}

/// `f : N → … → S → N := fun _ … h => h.0`, with `padding` leading binders
/// (they only put questions before the one that matters).
fn data_out_of_a_proof(padding: usize) -> DefinitionVal {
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
    let base = replayer_with(&proof_of_data()).env().clone();
    let f = ExportDecl::Definition(data_out_of_a_proof(0));
    let mut checked = Vec::new();
    for asked in 0..TICKS {
        let mut env = base.clone();
        arm_expired_deadline(asked);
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
/// the point of expiry is the declaration. Without a deadline each of them is
/// rejected, and for its projection.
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
        let f = ExportDecl::Definition(data_out_of_a_proof(padding));
        let without = replayer_with(&prelude).replay(&f).outcome;
        assert!(
            matches!(&without, ReplayOutcome::Rejected { reason }
                if reason.contains("data cannot be projected out of a proof")),
            "padding {padding}, no deadline: {without:?}"
        );
        let mut r = replayer_with(&prelude);
        r.set_per_decl_time_budget(Some(Duration::ZERO));
        let outcome = r.replay(&f).outcome;
        disarm();
        if outcome.is_checked() || r.env().contains(&n("f")) {
            checked.push(padding);
        }
    }
    assert!(
        checked.is_empty(),
        "reported Checked under a deadline, with {checked:?} leading binders"
    );
}

/// A `Replayer` leaves its deadline armed on the thread. Whatever uses the
/// kernel there afterwards does so under that deadline, and may be refused
/// for it; it must not be let through because of it.
#[test]
fn a_deadline_left_by_a_replayer_lets_nothing_through() {
    let base = replayer_with(&proof_of_data()).env().clone();
    let f = data_out_of_a_proof(0);
    let mut accepted = Vec::new();
    for asked in 0..TICKS {
        let mut replayer = replayer_with(&[]);
        replayer.set_per_decl_time_budget(Some(Duration::ZERO));
        let _ = replayer.replay(&axiom("M", type0()));
        for _ in 0..asked {
            let _ = deadline::is_expired();
        }
        // No budget is set from here on: the caller does not know of one.
        let mut env = base.clone();
        let by_info = check_constant_info(&mut env, ConstantInfo::Definition(f.clone()));
        if by_info.is_ok() || env.contains(&n("f")) {
            accepted.push(format!("check_constant_info {asked}"));
        }
        let _ = replayer.replay(&axiom("M2", type0()));
        for _ in 0..asked {
            let _ = deadline::is_expired();
        }
        let mut env = base.clone();
        let by_decl = check_declaration(
            &mut env,
            Declaration::Definition {
                name: f.common.name.clone(),
                univ_params: vec![],
                ty: f.common.ty.clone(),
                val: f.value.clone(),
                hint: f.hints,
            },
        );
        if by_decl.is_ok() || env.contains(&n("f")) {
            accepted.push(format!("check_declaration {asked}"));
        }
        disarm();
    }
    assert!(
        accepted.is_empty(),
        "`f : S → N := fun h => h.0` was added after this many questions: {accepted:?}"
    );
}

// ---------------------------------------------------------------------------
// The converse, through the drivers
// ---------------------------------------------------------------------------

/// What a record that is not `Checked` leaves in the environment.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaves {
    Nothing,
    /// The first `quot` record makes the kernel install its own four
    /// primitives before the record is compared with one of them; they may
    /// stay, and the names are held back by the replayer.
    ThePrimitives,
}

/// Replay `decl` after `prelude` under every fuel budget up to its cost, and
/// under a deadline that expires at every one of `TICKS` points, by
/// `replay_decl` and by `Replayer` (fuel; it arms the deadline itself).
fn assert_never_checked_with_a_budget_spent(
    prelude: &[ExportDecl],
    decl: &ExportDecl,
    leaves: Leaves,
) {
    let what = decl.primary_name();
    let own = names_of(decl);
    let fresh = || replayer_with(prelude);
    let present = |env: &Environment| own.iter().any(|m| env.contains(m));
    let base = fresh().env().clone();
    let mut r = fresh();
    r.set_per_decl_fuel(Some(u64::MAX / 2));
    let whole = r.replay(decl).outcome;
    assert!(whole.is_checked(), "{what}: {whole:?}");
    let cost = fuel::used();
    disarm();
    assert!(cost > 0, "{what} charges nothing");

    let mut faults: Vec<String> = Vec::new();
    let (mut accepted, mut cut) = (0, 0);
    let mut hold = |at: String, outcome: ReplayOutcome, env: &Environment, spent: bool| {
        match outcome {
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
                // A block whose un-nesting was cut is named by the nesting.
                if feature != RESOURCE_LIMIT && feature != NESTED_INDUCTIVES {
                    faults.push(format!("{at}: named {feature}"));
                }
                if leaves == Leaves::Nothing && present(env) {
                    faults.push(format!("{at}: a name was left in the environment"));
                }
            }
            ReplayOutcome::Rejected { reason } => {
                faults.push(format!("{at}: a limit reported as a rejection: {reason}"));
            }
        }
    };
    for budget in 1..=cost + 1 {
        let mut r = fresh();
        r.set_per_decl_fuel(Some(budget));
        let outcome = r.replay(decl).outcome;
        let spent = fuel::used() >= budget;
        disarm();
        hold(format!("Replayer, fuel {budget}"), outcome, r.env(), spent);

        let mut env = base.clone();
        fuel::set_budget(Some(budget));
        let outcome = replay_decl(&mut env, decl).outcome;
        let spent = fuel::used() >= budget;
        disarm();
        hold(format!("replay_decl, fuel {budget}"), outcome, &env, spent);
    }
    for asked in 0..TICKS {
        let mut env = base.clone();
        arm_expired_deadline(asked);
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
    let prelude = [axiom("N", type0())];
    // The inferred type is the declared one as written: the last question
    // asks no limit.
    let id = definition(
        "id",
        arrow("x", cnst("N"), cnst("N")),
        lam("x", cnst("N"), Expr::BVar(0)),
    );
    assert_never_checked_with_a_budget_spent(
        &prelude,
        &ExportDecl::Definition(id),
        Leaves::Nothing,
    );
}

#[test]
fn a_bundle_is_never_checked_with_a_budget_spent() {
    // inductive B : Type | leaf : B | node : B → B
    let b = bundle(
        &Environment::new(),
        &[],
        0,
        spec(
            "B",
            type0(),
            vec![
                ("B.leaf", cnst("B")),
                ("B.node", arrow("b", cnst("B"), cnst("B"))),
            ],
        ),
    );
    assert_never_checked_with_a_budget_spent(&[], &b, Leaves::Nothing);
}

#[test]
fn a_nested_bundle_is_never_checked_with_a_budget_spent() {
    // inductive T : Prop | node : W T → T
    let w = container(&Environment::new());
    let r = replayer_with(std::slice::from_ref(&w));
    let t = nested_bundle(
        r.env(),
        spec(
            "T",
            prop(),
            vec![("T.node", arrow("x", app(cnst("W"), cnst("T")), cnst("T")))],
        ),
    );
    assert_never_checked_with_a_budget_spent(&[w], &t, Leaves::Nothing);
}

/// The first `quot` record: the kernel makes its primitives and the record is
/// held against the one of its name.
#[test]
fn a_quot_record_is_never_checked_with_a_budget_spent() {
    let quots = quot_records();
    assert_never_checked_with_a_budget_spent(&[eq_bundle()], &quots[0], Leaves::ThePrimitives);
}

/// A later `quot` record is held against a primitive that is there already:
/// the comparison alone is its check.
#[test]
fn a_later_quot_record_is_never_checked_with_a_budget_spent() {
    let quots = quot_records();
    assert_never_checked_with_a_budget_spent(
        &[eq_bundle(), quots[0].clone()],
        &quots[1],
        Leaves::ThePrimitives,
    );
}
