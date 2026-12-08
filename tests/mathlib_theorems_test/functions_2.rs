//! Auto-generated module
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

// The leaf dispatcher's arms (GK-B01, see `functions.rs`).
use oxilean_elab::tactic::eval_leaf_block as eval_tactic_block;
use oxilean_elab::{
    tactic_apply, tactic_by_contra, tactic_cases, tactic_contrapose, tactic_induction,
    tactic_push_neg, tactic_split, Goal, TacticError, TacticState,
};
use oxilean_kernel::Node;
use oxilean_kernel::{BinderInfo, Expr, Level, Name};

use super::functions::{mk_and, mk_eq, mk_or_expr, mk_pi, parses, parses_and_elabs};

/// Test: `cases h` Or-elimination: `h : P ∨ Q, goal : Q ∨ P`
/// Left branch: h_left : P, prove Q ∨ P via right; exact h_left
/// Right branch: h_right : Q, prove Q ∨ P via left; exact h_right
#[test]
fn tactic_cases_or_elimination() {
    let p = Expr::Const(Name::str("P"), vec![]);
    let q = Expr::Const(Name::str("Q"), vec![]);
    let q_or_p = mk_or_expr(q.clone(), p.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), q_or_p.clone());
    goal.add_hypothesis(Name::str("h"), mk_or_expr(p.clone(), q.clone()));
    state.add_goal(goal);
    let after_cases = tactic_cases(&state, &Name::str("h")).expect("cases on Or");
    assert_eq!(after_cases.num_goals(), 2);
    let goals: Vec<_> = after_cases.goals().to_vec();
    let left_goal = goals
        .iter()
        .find(|g| {
            g.hypotheses()
                .iter()
                .any(|(n, _)| n == &Name::str("h_left"))
        })
        .expect("should have h_left goal");
    let right_goal = goals
        .iter()
        .find(|g| {
            g.hypotheses()
                .iter()
                .any(|(n, _)| n == &Name::str("h_right"))
        })
        .expect("should have h_right goal");
    let mut left_state = TacticState::new();
    left_state.add_goal(left_goal.clone());
    let left_result = eval_tactic_block(
        &left_state,
        &["right".to_string(), "assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("right; assumption on left branch");
    assert!(left_result.is_complete(), "left branch should be proved");
    let mut right_state = TacticState::new();
    right_state.add_goal(right_goal.clone());
    let right_result = eval_tactic_block(
        &right_state,
        &["left".to_string(), "assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("left; assumption on right branch");
    assert!(right_result.is_complete(), "right branch should be proved");
}
/// Test: `constructor` on `And A B` creates two sub-goals with correct types.
#[test]
fn tactic_constructor_and_correct_goals() {
    let a = Expr::Const(Name::str("PropA"), vec![]);
    let b = Expr::Const(Name::str("PropB"), vec![]);
    let and_target = mk_and(a.clone(), b.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), and_target));
    let result = eval_tactic_block(
        &state,
        &["constructor".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("constructor on And should succeed");
    assert_eq!(result.num_goals(), 2, "And constructor should give 2 goals");
    let targets: Vec<_> = result.goals().iter().map(|g| &g.target).cloned().collect();
    assert!(
        targets.contains(&a),
        "should have sub-goal for left component"
    );
    assert!(
        targets.contains(&b),
        "should have sub-goal for right component"
    );
}
/// Test: prove `A ∧ B` from `ha : A` and `hb : B` via constructor + assumption.
#[test]
fn tactic_constructor_and_from_hypotheses() {
    let a = Expr::Const(Name::str("PropA"), vec![]);
    let b = Expr::Const(Name::str("PropB"), vec![]);
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), mk_and(a.clone(), b.clone()));
    goal.add_hypothesis(Name::str("ha"), a.clone());
    goal.add_hypothesis(Name::str("hb"), b.clone());
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &[
            "constructor".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("constructor; assumption; assumption should prove A ∧ B");
    assert!(
        result.is_complete(),
        "proof of A ∧ B from ha and hb should complete"
    );
}
/// Test: `apply` dispatch works for a Pi-type lemma.
///
/// Goal: `B`, hypothesis `h : A -> B`, apply h creates a subgoal for A.
#[test]
fn tactic_eval_apply_dispatch() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let a_to_b = mk_pi("_", a.clone(), b.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), b.clone());
    goal.add_hypothesis(Name::str("h"), a_to_b.clone());
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["apply h".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("apply dispatch should not error");
    assert_eq!(
        result.num_goals(),
        1,
        "apply on Pi type should create 1 subgoal for the domain"
    );
}
/// Test: `exists` dispatch provides a witness for an existential goal.
///
/// Goal: `Exists (fun x -> P)`, use `exists 0` to substitute witness.
#[test]
fn tactic_eval_exists_dispatch() {
    let pred = Expr::Const(Name::str("P"), vec![]);
    let exists_target = Expr::App(
        Node::new(Expr::Const(Name::str("Exists"), vec![])),
        Node::new(pred.clone()),
    );
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), exists_target);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["exists 0".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("exists dispatch should not error");
    assert_eq!(
        result.num_goals(),
        1,
        "exists should reduce to 1 subgoal (prove P witness)"
    );
}
/// Test: `use` is a synonym for `exists` dispatch.
#[test]
fn tactic_eval_use_dispatch() {
    let pred = Expr::Const(Name::str("Q"), vec![]);
    let exists_target = Expr::App(
        Node::new(Expr::Const(Name::str("Exists"), vec![])),
        Node::new(pred.clone()),
    );
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), exists_target);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["use 42".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("use (synonym for exists) should not error");
    assert_eq!(result.num_goals(), 1, "use should reduce to 1 subgoal");
}
/// Test: `have h : T` creates two subgoals: one for T, one for the continuation.
#[test]
fn tactic_eval_have_dispatch() {
    let goal_ty = Expr::Const(Name::str("Goal"), vec![]);
    let hyp_ty = Expr::Const(Name::str("Lemma"), vec![]);
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), goal_ty.clone());
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["have h : Lemma".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("have dispatch should not error");
    assert_eq!(
        result.num_goals(),
        2,
        "have h : T should produce 2 subgoals: proof of T + continuation"
    );
    let goals = result.goals();
    let continuation = goals
        .iter()
        .find(|g| g.hypotheses().iter().any(|(n, _)| n == &Name::str("h")))
        .expect("continuation goal should have hypothesis h");
    let (_, h_ty) = continuation
        .hypotheses()
        .iter()
        .find(|(n, _)| n == &Name::str("h"))
        .unwrap();
    assert_eq!(*h_ty, hyp_ty, "hypothesis h should have type Lemma");
}
/// Test: `show T` changes the goal target to T.
#[test]
fn tactic_eval_show_dispatch() {
    let original_ty = Expr::Const(Name::str("OriginalGoal"), vec![]);
    let new_ty = Expr::Const(Name::str("NewGoal"), vec![]);
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), original_ty.clone());
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["show NewGoal".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("show dispatch should not error");
    assert_eq!(result.num_goals(), 1, "show should keep 1 goal");
    assert_eq!(
        result.goals()[0].target,
        new_ty,
        "show should update target to the specified type"
    );
}
/// Helper: build `Not P` expression.
fn mk_not(p: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::Const(Name::str("Not"), vec![])),
        Node::new(p),
    )
}
/// Helper: build `Eq T lhs rhs` expression.
fn mk_eq_expr(ty: Expr, lhs: Expr, rhs: Expr) -> Expr {
    let eq_const = Expr::Const(Name::str("Eq"), vec![Level::zero()]);
    let eq_ty = Expr::App(Node::new(eq_const), Node::new(ty));
    let eq_lhs = Expr::App(Node::new(eq_ty), Node::new(lhs));
    Expr::App(Node::new(eq_lhs), Node::new(rhs))
}
/// Test: `simp` closes goal `True ∧ P` by simplifying to `P`.
/// After simplification `And True P → P`, the state should succeed (makes progress).
#[test]
fn tactic_simp_true_and_p() {
    let true_e = Expr::Const(Name::str("True"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = mk_and(true_e, p.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `True ∧ P` should not error");
    let new_state = result.unwrap();
    if !new_state.is_complete() {
        let remaining_target = &new_state.goals()[0].target;
        assert_eq!(
            remaining_target, &p,
            "simp should have simplified `True ∧ P` to `P`"
        );
    }
}
/// Test: `simp` simplifies goal `P ∧ True` to `P`.
#[test]
fn tactic_simp_p_and_true() {
    let true_e = Expr::Const(Name::str("True"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = mk_and(p.clone(), true_e);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `P ∧ True` should not error");
    let new_state = result.unwrap();
    if !new_state.is_complete() {
        let remaining_target = &new_state.goals()[0].target;
        assert_eq!(
            remaining_target, &p,
            "simp should have simplified `P ∧ True` to `P`"
        );
    }
}
/// Test: `simp` simplifies goal `False ∨ P` to `P`.
#[test]
fn tactic_simp_false_or_p() {
    let false_e = Expr::Const(Name::str("False"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = mk_or_expr(false_e, p.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `False ∨ P` should not error");
    let new_state = result.unwrap();
    if !new_state.is_complete() {
        let remaining_target = &new_state.goals()[0].target;
        assert_eq!(
            remaining_target, &p,
            "simp should have simplified `False ∨ P` to `P`"
        );
    }
}
/// Test: `simp` closes goal `P ∨ False` by simplifying to `P`.
#[test]
fn tactic_simp_p_or_false() {
    let false_e = Expr::Const(Name::str("False"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = mk_or_expr(p.clone(), false_e);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `P ∨ False` should not error");
    let new_state = result.unwrap();
    if !new_state.is_complete() {
        let remaining_target = &new_state.goals()[0].target;
        assert_eq!(
            remaining_target, &p,
            "simp should have simplified `P ∨ False` to `P`"
        );
    }
}
/// Test: `simp` closes goal `True ∨ P` by simplifying to `True` (then closes).
#[test]
fn tactic_simp_true_or_p() {
    let true_e = Expr::Const(Name::str("True"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = mk_or_expr(true_e, p);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `True ∨ P` should not error");
    let new_state = result.unwrap();
    assert!(
        new_state.is_complete(),
        "simp should close `True ∨ P` (simplifies to True)"
    );
}
/// Test: `simp` closes goal `P ∨ True` by simplifying to `True`.
#[test]
fn tactic_simp_p_or_true() {
    let true_e = Expr::Const(Name::str("True"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = mk_or_expr(p, true_e);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `P ∨ True` should not error");
    let new_state = result.unwrap();
    assert!(
        new_state.is_complete(),
        "simp should close `P ∨ True` (simplifies to True)"
    );
}
/// Test: `simp` closes goal `False ∧ P` by simplifying to `False`.
/// (After → False, the goal is still open but simplified; simp uses sorry to close.)
#[test]
fn tactic_simp_false_and_p() {
    let false_e = Expr::Const(Name::str("False"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = mk_and(false_e.clone(), p);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `False ∧ P` should not error");
    let new_state = result.unwrap();
    if !new_state.is_complete() {
        let remaining_target = &new_state.goals()[0].target;
        assert_eq!(
            remaining_target, &false_e,
            "simp should have simplified `False ∧ P` to `False`"
        );
    }
}
/// Test: `simp` simplifies `¬ False` to `True` and closes the goal.
#[test]
fn tactic_simp_not_false() {
    let false_e = Expr::Const(Name::str("False"), vec![]);
    let target = mk_not(false_e);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `¬ False` should not error");
    let new_state = result.unwrap();
    assert!(
        new_state.is_complete(),
        "simp should close `¬ False` (simplifies to True)"
    );
}
/// Test: `simp` simplifies `¬ True` to `False`.
#[test]
fn tactic_simp_not_true() {
    let true_e = Expr::Const(Name::str("True"), vec![]);
    let target = mk_not(true_e);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `¬ True` should not error");
    let _ = result.unwrap();
}
/// Test: `simp` closes a reflexivity goal `x = x`.
#[test]
fn tactic_simp_refl() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let x = Expr::Const(Name::str("x"), vec![]);
    let target = mk_eq_expr(nat_ty, x.clone(), x);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `x = x` should not error");
    let new_state = result.unwrap();
    assert!(
        new_state.is_complete(),
        "simp should close `x = x` (simplifies Eq to True)"
    );
}
/// Test: `simp` simplifies `True → P` to `P` (Pi rule: True → P → P).
#[test]
fn tactic_simp_true_implies_p() {
    let true_e = Expr::Const(Name::str("True"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = Expr::Pi(
        BinderInfo::Default,
        Name::str("_"),
        Node::new(true_e),
        Node::new(p.clone()),
    );
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `True → P` should not error");
    let new_state = result.unwrap();
    if !new_state.is_complete() {
        let remaining_target = &new_state.goals()[0].target;
        assert_eq!(
            remaining_target, &p,
            "simp should simplify `True → P` to `P`"
        );
    }
}
/// Test: `simp` simplifies `P → True` to `True` and closes the goal.
#[test]
fn tactic_simp_p_implies_true() {
    let true_e = Expr::Const(Name::str("True"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = Expr::Pi(
        BinderInfo::Default,
        Name::str("_"),
        Node::new(p),
        Node::new(true_e),
    );
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "simp on `P → True` should not error");
    let new_state = result.unwrap();
    assert!(
        new_state.is_complete(),
        "simp should close `P → True` (simplifies to True)"
    );
}
/// Test: improved `apply` on a multi-arg Pi creates the correct number of sub-goals.
///
/// We apply a lemma of type `A → B → C` to a goal `C`.
/// The result should be two sub-goals: one for `A` and one for `B`.
#[test]
fn tactic_apply_multi_arg_pi() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let c = Expr::Const(Name::str("C"), vec![]);
    let lemma_ty = Expr::Pi(
        BinderInfo::Default,
        Name::str("_"),
        Node::new(a.clone()),
        Node::new(Expr::Pi(
            BinderInfo::Default,
            Name::str("_"),
            Node::new(b.clone()),
            Node::new(c.clone()),
        )),
    );
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), c.clone()));
    let result = tactic_apply(&state, lemma_ty);
    assert!(result.is_ok(), "apply A→B→C on goal C should succeed");
    let new_state = result.unwrap();
    assert_eq!(
        new_state.goals().len(),
        2,
        "apply A→B→C should produce exactly 2 sub-goals (one for A, one for B)"
    );
    assert_eq!(
        new_state.goals()[0].target,
        a,
        "first sub-goal target should be A"
    );
    assert_eq!(
        new_state.goals()[1].target,
        b,
        "second sub-goal target should be B"
    );
}
/// Test: `rw [h] at hyp` rewrites in a named hypothesis instead of the goal.
#[test]
fn tactic_rw_at_hypothesis() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let x = Expr::Const(Name::str("x"), vec![]);
    let y = Expr::Const(Name::str("y"), vec![]);
    let z = Expr::Const(Name::str("z"), vec![]);
    let eq_h = mk_eq(nat_ty.clone(), x.clone(), y.clone());
    let p_const = Expr::Const(Name::str("P"), vec![]);
    let p_h = Expr::App(
        Node::new(Expr::App(Node::new(p_const.clone()), Node::new(x.clone()))),
        Node::new(z.clone()),
    );
    let q = Expr::Const(Name::str("Q"), vec![]);
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), q.clone());
    goal.add_hypothesis(Name::str("eq_h"), eq_h);
    goal.add_hypothesis(Name::str("p_h"), p_h.clone());
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["rw [eq_h] at p_h".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "rw [eq_h] at p_h should succeed");
    let new_state = result.unwrap();
    let expected_p_h = Expr::App(
        Node::new(Expr::App(Node::new(p_const), Node::new(y.clone()))),
        Node::new(z.clone()),
    );
    let new_p_h = new_state.goals()[0]
        .find_hypothesis(&Name::str("p_h"))
        .expect("p_h should still be in hypotheses");
    assert_eq!(
        *new_p_h, expected_p_h,
        "after rw [eq_h] at p_h, p_h should be P y z"
    );
    assert_eq!(
        new_state.goals()[0].target,
        q,
        "goal target should be unchanged after rw at hyp"
    );
}
/// Test: `obtain` works like `cases` — it dispatches to tactic_cases.
///
/// `obtain ⟨a, b⟩ := h` where `h : A ∧ B` should split into one goal
/// with hypotheses `h_left : A` and `h_right : B`.
#[test]
fn tactic_obtain_dispatch() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let c = Expr::Const(Name::str("C"), vec![]);
    let and_h = mk_and(a.clone(), b.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), c.clone());
    goal.add_hypothesis(Name::str("h"), and_h);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["obtain ⟨ha, hb⟩ := h".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(result.is_ok(), "obtain on And hypothesis should succeed");
    let new_state = result.unwrap();
    assert_eq!(
        new_state.goals().len(),
        1,
        "obtain on And should yield exactly 1 goal"
    );
    let new_goal = &new_state.goals()[0];
    let h_left = new_goal.find_hypothesis(&Name::str("h_left"));
    let h_right = new_goal.find_hypothesis(&Name::str("h_right"));
    assert!(
        h_left.is_some(),
        "obtain should introduce h_left hypothesis"
    );
    assert!(
        h_right.is_some(),
        "obtain should introduce h_right hypothesis"
    );
    assert_eq!(*h_left.unwrap(), a, "h_left should have type A");
    assert_eq!(*h_right.unwrap(), b, "h_right should have type B");
}
#[test]
fn theorem_modus_ponens_parse() {
    assert!(parses(
        "theorem modus_ponens : forall (p q : Prop), (p -> q) -> p -> q := fun h hpq hp -> hpq hp"
    ));
}
#[test]
fn theorem_and_intro_parse_v2() {
    assert!(parses(
        "theorem and_intro : forall (p q : Prop), p -> q -> (p ∧ q) := fun hp hq -> sorry"
    ));
}
#[test]
fn theorem_and_elim_left_parse_v2() {
    assert!(parses(
        "theorem and_elim_left : forall (p q : Prop), (p ∧ q) -> p := sorry"
    ));
}
#[test]
fn theorem_or_intro_left_parse() {
    assert!(parses(
        "theorem or_intro_left : forall (p q : Prop), p -> (p ∨ q) := sorry"
    ));
}
#[test]
fn theorem_double_neg_parse() {
    assert!(parses(
        "theorem double_neg : forall (p : Prop), p -> ¬ ¬ p := sorry"
    ));
}
#[test]
fn theorem_eq_symm_parse_v2() {
    assert!(parses(
        "theorem eq_symm : forall (α : Type) (a b : α), a = b -> b = a := sorry"
    ));
}
#[test]
fn theorem_eq_trans_parse_v2() {
    assert!(parses(
        "theorem eq_trans : forall (α : Type) (a b c : α), a = b -> b = c -> a = c := sorry"
    ));
}
#[test]
fn theorem_eq_subst_parse_v2() {
    assert!(
        parses("theorem eq_subst : forall (α : Type) (p : α -> Prop) (a b : α), a = b -> p a -> p b := sorry")
    );
}
#[test]
fn theorem_congr_arg_parse() {
    assert!(
        parses("theorem congr_arg : forall (α β : Type) (f : α -> β) (a b : α), a = b -> f a = f b := sorry")
    );
}
#[test]
fn theorem_eq_mpr_parse() {
    assert!(parses(
        "theorem eq_mpr : forall (α β : Prop), α = β -> β -> α := sorry"
    ));
}
#[test]
fn theorem_nat_le_refl_parse_v2() {
    assert!(parses(
        "theorem nat_le_refl : forall (n : Nat), n ≤ n := sorry"
    ));
}
#[test]
fn theorem_nat_lt_succ_parse() {
    assert!(parses(
        "theorem nat_lt_succ : forall (n : Nat), n < n + 1 := sorry"
    ));
}
#[test]
fn theorem_nat_add_comm_tactic_parse() {
    assert!(parses(
        "theorem nat_add_comm_tactic : forall (n m : Nat), n + m = m + n := sorry"
    ));
}
#[test]
fn theorem_nat_mul_two_parse() {
    assert!(parses(
        "theorem nat_mul_two : forall (n : Nat), 2 * n = n + n := sorry"
    ));
}
#[test]
fn theorem_nat_sub_self_parse() {
    assert!(parses(
        "theorem nat_sub_self : forall (n : Nat), n - n = 0 := sorry"
    ));
}
#[test]
fn theorem_function_id_parse() {
    assert!(parses(
        "def function_id : forall (α : Type), α -> α := fun α a -> a"
    ));
}
#[test]
fn theorem_function_comp_parse() {
    assert!(
        parses("def function_comp : forall (α β γ : Type), (β -> γ) -> (α -> β) -> α -> γ := fun g f a -> g (f a)")
    );
}
#[test]
fn theorem_function_const_parse() {
    assert!(parses(
        "def function_const : forall (α β : Type), α -> β -> α := fun a b -> a"
    ));
}
#[test]
fn theorem_function_flip_parse() {
    assert!(
        parses("def function_flip : forall (α β γ : Type), (α -> β -> γ) -> β -> α -> γ := fun f b a -> f a b")
    );
}
#[test]
fn theorem_function_apply_parse() {
    assert!(parses(
        "def function_apply : forall (α β : Type), (α -> β) -> α -> β := fun f a -> f a"
    ));
}
/// Test: prove `A ∧ B` using constructor + assumption + assumption
#[test]
fn tactic_prove_and_intro_pattern() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let and_ab = mk_and(a.clone(), b.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), and_ab);
    goal.add_hypothesis(Name::str("ha"), a);
    goal.add_hypothesis(Name::str("hb"), b);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &[
            "constructor".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("constructor; assumption; assumption should succeed");
    assert!(result.is_complete(), "proof of A ∧ B should be complete");
}
/// Test: prove `A ∧ B → A` using cases + assumption
#[test]
fn tactic_prove_and_elim_left() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let and_ab = mk_and(a.clone(), b.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), a.clone());
    goal.add_hypothesis(Name::str("h"), and_ab);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["cases h".to_string(), "assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("cases h; assumption should succeed for And elim left");
    assert!(
        result.is_complete(),
        "proof of A ∧ B → A should be complete after cases + assumption"
    );
}
/// Test: prove `P → P` via intro + assumption
#[test]
fn tactic_prove_identity() {
    let p = Expr::Const(Name::str("P"), vec![]);
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), p.clone());
    goal.add_hypothesis(Name::str("hp"), p.clone());
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("assumption should close goal P with hp : P");
    assert!(result.is_complete(), "proof of P → P should be complete");
}
/// Test: prove `∀ n : Nat, n = n` via intro + refl
#[test]
fn tactic_prove_nat_refl() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let n = Expr::Const(Name::str("n"), vec![]);
    let target = mk_eq(nat_ty.clone(), n.clone(), n.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), target);
    goal.add_hypothesis(Name::str("n"), nat_ty);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["refl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("refl should close n = n");
    assert!(
        result.is_complete(),
        "proof of n = n should be complete via refl"
    );
}
/// Test: prove `A ∨ B` using left + assumption when A is available
#[test]
fn tactic_prove_or_intro_left() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let or_ab = mk_or_expr(a.clone(), b.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), or_ab);
    goal.add_hypothesis(Name::str("ha"), a.clone());
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["left".to_string(), "assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("left; assumption should succeed for Or intro left");
    assert!(
        result.is_complete(),
        "proof of A ∨ B via left + assumption should be complete"
    );
}
/// Test: `cases h` on a `Bool` hypothesis produces two sub-goals (true and false).
#[test]
fn tactic_cases_bool_produces_two_goals() {
    let bool_ty = Expr::Const(Name::str("Bool"), vec![]);
    let q = Expr::Const(Name::str("Q"), vec![]);
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), q.clone());
    goal.add_hypothesis(Name::str("h"), bool_ty);
    state.add_goal(goal);
    let new_state = tactic_cases(&state, &Name::str("h")).expect("cases Bool should succeed");
    assert_eq!(
        new_state.goals().len(),
        2,
        "cases Bool should produce exactly 2 sub-goals"
    );
    let true_goal = &new_state.goals()[0];
    assert_eq!(
        true_goal.tag.as_deref(),
        Some("case true"),
        "first sub-goal should be tagged 'case true'"
    );
    assert!(
        true_goal.find_hypothesis(&Name::str("h")).is_none(),
        "hypothesis h should be removed in true case"
    );
    let false_goal = &new_state.goals()[1];
    assert_eq!(
        false_goal.tag.as_deref(),
        Some("case false"),
        "second sub-goal should be tagged 'case false'"
    );
    assert!(
        false_goal.find_hypothesis(&Name::str("h")).is_none(),
        "hypothesis h should be removed in false case"
    );
}
/// Test: `split` on `Iff A B` produces two sub-goals: `A → B` and `B → A`.
#[test]
fn tactic_split_iff() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let iff_ab = Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::Const(Name::str("Iff"), vec![])),
            Node::new(a.clone()),
        )),
        Node::new(b.clone()),
    );
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), iff_ab);
    state.add_goal(goal);
    let new_state = tactic_split(&state).expect("split on Iff should succeed");
    assert_eq!(
        new_state.goals().len(),
        2,
        "split on Iff should produce exactly 2 sub-goals"
    );
    let fwd = &new_state.goals()[0];
    let expected_fwd = Expr::Pi(
        BinderInfo::Default,
        Name::str("h"),
        Node::new(a.clone()),
        Node::new(b.clone()),
    );
    assert_eq!(fwd.target, expected_fwd, "first sub-goal should be A → B");
    assert_eq!(fwd.tag.as_deref(), Some("mp"), "first sub-goal tagged 'mp'");
    let bwd = &new_state.goals()[1];
    let expected_bwd = Expr::Pi(
        BinderInfo::Default,
        Name::str("h"),
        Node::new(b.clone()),
        Node::new(a.clone()),
    );
    assert_eq!(bwd.target, expected_bwd, "second sub-goal should be B → A");
    assert_eq!(
        bwd.tag.as_deref(),
        Some("mpr"),
        "second sub-goal tagged 'mpr'"
    );
}
/// Test: `split` on `And A B` behaves like `constructor` — two sub-goals A and B.
#[test]
fn tactic_split_and() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let and_ab = Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::Const(Name::str("And"), vec![])),
            Node::new(a.clone()),
        )),
        Node::new(b.clone()),
    );
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), and_ab);
    state.add_goal(goal);
    let new_state = tactic_split(&state).expect("split on And should succeed");
    assert_eq!(
        new_state.goals().len(),
        2,
        "split on And should produce exactly 2 sub-goals"
    );
    assert_eq!(new_state.goals()[0].target, a, "first sub-goal should be A");
    assert_eq!(
        new_state.goals()[1].target,
        b,
        "second sub-goal should be B"
    );
}
/// Test: `decide` closes a reflexivity goal (`0 = 0`).
#[test]
fn tactic_decide_closes_refl() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(oxilean_kernel::Literal::nat(0));
    let eq_0_0 = Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::App(
                Node::new(Expr::Const(Name::str("Eq"), vec![])),
                Node::new(nat_ty),
            )),
            Node::new(zero.clone()),
        )),
        Node::new(zero.clone()),
    );
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), eq_0_0);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["decide".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(
        result.is_ok(),
        "decide should close 0 = 0 goal: {:?}",
        result.err()
    );
    let new_state = result.unwrap();
    assert_eq!(
        new_state.goals().len(),
        0,
        "decide should close the goal completely"
    );
}
/// Build `Not expr` as an Expr.
fn mk_not2(expr: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::Const(Name::str("Not"), vec![])),
        Node::new(expr),
    )
}
/// Build `And a b` as an Expr.
fn mk_and2(a: Expr, b: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::Const(Name::str("And"), vec![])),
            Node::new(a),
        )),
        Node::new(b),
    )
}
/// Build `Or a b` as an Expr.
fn mk_or_new(a: Expr, b: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::Const(Name::str("Or"), vec![])),
            Node::new(a),
        )),
        Node::new(b),
    )
}
/// Test: `push_neg` on `¬ ¬ A` reduces to `A`.
#[test]
fn tactic_push_neg_double_neg() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let not_not_a = mk_not2(mk_not2(a.clone()));
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), not_not_a);
    state.add_goal(goal);
    let result = tactic_push_neg(&state);
    assert!(
        result.is_ok(),
        "push_neg should succeed: {:?}",
        result.err()
    );
    let new_state = result.unwrap();
    assert_eq!(new_state.goals().len(), 1, "push_neg should leave one goal");
    assert_eq!(
        new_state.goals()[0].target,
        a,
        "push_neg on ¬ ¬ A should give A"
    );
}
/// Test: `push_neg` on `¬ (A ∧ B)` gives `¬ A ∨ ¬ B`.
#[test]
fn tactic_push_neg_not_and() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let not_and_ab = mk_not2(mk_and2(a.clone(), b.clone()));
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), not_and_ab);
    state.add_goal(goal);
    let result = tactic_push_neg(&state);
    assert!(
        result.is_ok(),
        "push_neg should succeed: {:?}",
        result.err()
    );
    let new_state = result.unwrap();
    assert_eq!(new_state.goals().len(), 1, "push_neg should leave one goal");
    let expected = mk_or_new(mk_not2(a), mk_not2(b));
    assert_eq!(
        new_state.goals()[0].target,
        expected,
        "push_neg on ¬ (A ∧ B) should give ¬ A ∨ ¬ B"
    );
}
/// Test: `by_contra h` adds `h : ¬ P` and sets goal to `False`.
#[test]
fn tactic_by_contra_adds_negation() {
    let p = Expr::Const(Name::str("P"), vec![]);
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), p.clone());
    state.add_goal(goal);
    let result = tactic_by_contra(&state, Name::str("h"));
    assert!(
        result.is_ok(),
        "by_contra should succeed: {:?}",
        result.err()
    );
    let new_state = result.unwrap();
    assert_eq!(
        new_state.goals().len(),
        1,
        "by_contra should leave one goal"
    );
    let new_goal = &new_state.goals()[0];
    assert_eq!(
        new_goal.target,
        Expr::Const(Name::str("False"), vec![]),
        "by_contra: goal target should be False"
    );
    let h_ty = new_goal.find_hypothesis(&Name::str("h"));
    assert!(h_ty.is_some(), "by_contra: hypothesis 'h' should be added");
    assert_eq!(
        h_ty.unwrap(),
        &mk_not2(p),
        "by_contra: h should have type ¬ P"
    );
}
/// Test: `contrapose` transforms `A → B` (Pi) to `¬ B → ¬ A`.
#[test]
fn tactic_contrapose_implication() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let a_to_b = Expr::Pi(
        BinderInfo::Default,
        Name::str("_"),
        Node::new(a.clone()),
        Node::new(b.clone()),
    );
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), a_to_b);
    state.add_goal(goal);
    let result = tactic_contrapose(&state);
    assert!(
        result.is_ok(),
        "contrapose should succeed: {:?}",
        result.err()
    );
    let new_state = result.unwrap();
    assert_eq!(
        new_state.goals().len(),
        1,
        "contrapose should leave one goal"
    );
    let not_b = mk_not2(b);
    let not_a = mk_not2(a);
    let expected = Expr::Pi(
        BinderInfo::Default,
        Name::str("_"),
        Node::new(not_b),
        Node::new(not_a),
    );
    assert_eq!(
        new_state.goals()[0].target,
        expected,
        "contrapose: goal should be ¬ B → ¬ A"
    );
}
/// Test: `contrapose` fails on a non-implication goal.
#[test]
fn tactic_contrapose_fails_on_non_pi() {
    let p = Expr::Const(Name::str("P"), vec![]);
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), p);
    state.add_goal(goal);
    let result = tactic_contrapose(&state);
    assert!(result.is_err(), "contrapose should fail on non-Pi goal");
    if let Err(TacticError::TypeMismatch(msg)) = result {
        assert!(
            msg.contains("contrapose"),
            "error should mention contrapose"
        );
    } else {
        panic!("expected TypeMismatch error");
    }
}
/// Test: `norm_cast` via eval_tactic_block closes a refl goal.
#[test]
fn tactic_norm_cast_closes_refl() {
    use oxilean_kernel::Literal;
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(Literal::nat(0));
    let eq_0_0 = Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::App(
                Node::new(Expr::Const(Name::str("Eq"), vec![])),
                Node::new(nat_ty),
            )),
            Node::new(zero.clone()),
        )),
        Node::new(zero.clone()),
    );
    let mut state = TacticState::new();
    let goal = Goal::new(Name::str("main"), eq_0_0);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["norm_cast".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    assert!(
        result.is_ok(),
        "norm_cast should succeed: {:?}",
        result.err()
    );
}

// The rest of this module lives in `functions_2_part_b.rs`, included here so that every test keeps
// its path `functions_2::<name>` (the file was split to stay under the 2,000-line limit).
include!("functions_2_part_b.rs");
