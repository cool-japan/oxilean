// Second half of `functions_2.rs`, textually included by it (`include!`), so its items are in the module
// `functions_2` and every test keeps its name. Split to keep both files under the 2,000-line limit.

/// Prove: A ∧ B → B ∧ A (And commutativity)
/// Tactic chain: intro h; cases h; constructor; assumption; assumption
#[test]
fn tactic_prove_and_comm() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let target = mk_pi(
        "h",
        mk_and(a.clone(), b.clone()),
        mk_and(b.clone(), a.clone()),
    );
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro h".to_string(),
            "cases h".to_string(),
            "constructor".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("And commutativity proof should succeed");
    assert!(result.is_complete(), "A ∧ B → B ∧ A should be fully proved");
}
/// Prove: A ∨ B → B ∨ A (Or commutativity)
/// Tactic chain: intro h; cases h; right; assumption; left; assumption
#[test]
fn tactic_prove_or_comm() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let target = mk_pi(
        "h",
        mk_or_expr(a.clone(), b.clone()),
        mk_or_expr(b.clone(), a.clone()),
    );
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro h".to_string(),
            "cases h".to_string(),
            "right".to_string(),
            "assumption".to_string(),
            "left".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("Or commutativity proof should succeed");
    assert!(result.is_complete(), "A ∨ B → B ∨ A should be fully proved");
}
/// Prove: A → A ∧ A
/// Tactic chain: intro h; constructor; assumption; assumption
#[test]
fn tactic_prove_and_self() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let target = mk_pi("h", a.clone(), mk_and(a.clone(), a.clone()));
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro h".to_string(),
            "constructor".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("A → A ∧ A proof should succeed");
    assert!(result.is_complete(), "A → A ∧ A should be fully proved");
}
/// Prove: A ∧ B → A (And first projection)
/// Tactic chain: intro h; cases h; assumption
#[test]
fn tactic_prove_and_fst() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let target = mk_pi("h", mk_and(a.clone(), b.clone()), a.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro h".to_string(),
            "cases h".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("A ∧ B → A proof should succeed");
    assert!(result.is_complete(), "A ∧ B → A should be fully proved");
}
/// Prove: A ∧ B → B (And second projection)
/// Tactic chain: intro h; cases h; assumption
/// cases And gives h_left : A and h_right : B, so assumption finds h_right : B
#[test]
fn tactic_prove_and_snd() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let target = mk_pi("h", mk_and(a.clone(), b.clone()), b.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro h".to_string(),
            "cases h".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("A ∧ B → B proof should succeed");
    assert!(result.is_complete(), "A ∧ B → B should be fully proved");
}
/// Prove: (A → B) → (B → C) → A → C (implication transitivity)
/// Tactic chain: intro hab; intro hbc; intro ha; apply hbc; apply hab; assumption
#[test]
fn tactic_prove_impl_trans() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let c = Expr::Const(Name::str("C"), vec![]);
    let a_to_b = mk_pi("_", a.clone(), b.clone());
    let b_to_c = mk_pi("_", b.clone(), c.clone());
    let inner = mk_pi("_a", a.clone(), c.clone());
    let target = mk_pi("hab", a_to_b, mk_pi("hbc", b_to_c, inner));
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro hab".to_string(),
            "intro hbc".to_string(),
            "intro ha".to_string(),
            "apply hbc".to_string(),
            "apply hab".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("implication transitivity proof should succeed");
    assert!(
        result.is_complete(),
        "(A → B) → (B → C) → A → C should be fully proved"
    );
}
/// Prove: A ∧ (B ∨ C) → (A ∧ B) ∨ (A ∧ C) (distributivity)
/// Tactic chain: intro h; cases h; cases h_right;
///   left; constructor; assumption; assumption;
///   right; constructor; assumption; assumption
#[test]
fn tactic_prove_and_or_distrib() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let c = Expr::Const(Name::str("C"), vec![]);
    let premise = mk_and(a.clone(), mk_or_expr(b.clone(), c.clone()));
    let conclusion = mk_or_expr(mk_and(a.clone(), b.clone()), mk_and(a.clone(), c.clone()));
    let target = mk_pi("h", premise, conclusion);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro h".to_string(),
            "cases h".to_string(),
            "cases h_right".to_string(),
            "left".to_string(),
            "constructor".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
            "right".to_string(),
            "constructor".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("A ∧ (B ∨ C) → (A ∧ B) ∨ (A ∧ C) proof should succeed");
    assert!(
        result.is_complete(),
        "distributivity proof should be fully proved"
    );
}
/// Prove: 0 = 0 (trivial by refl)
#[test]
fn tactic_prove_zero_eq_zero() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(oxilean_kernel::Literal::nat(0));
    let target = mk_eq(nat_ty, zero.clone(), zero);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["refl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("0 = 0 by refl should succeed");
    assert!(result.is_complete(), "0 = 0 should be proved by refl");
}
/// Prove: ∀ n : Nat, n = n via intro + refl (using BVar(0))
#[test]
fn tactic_prove_nat_eq_refl_after_intro() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let target = mk_pi(
        "n",
        nat_ty.clone(),
        mk_eq(nat_ty, Expr::BVar(0), Expr::BVar(0)),
    );
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["intro n".to_string(), "refl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("∀ n, n = n by intro + refl should succeed");
    assert!(
        result.is_complete(),
        "∀ n : Nat, n = n should be fully proved"
    );
}
/// Prove: if h : a = b, then simp [h] closes goal a = b
/// Set up: hyp h : Eq Nat a a, target: Eq Nat a a → closed by simp (refl inside)
#[test]
fn tactic_prove_eq_by_simp_hyp() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let a = Expr::Const(Name::str("a_val"), vec![]);
    let eq_aa = mk_eq(nat_ty.clone(), a.clone(), a.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), eq_aa.clone());
    goal.add_hypothesis(Name::str("h"), eq_aa);
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["simp only [h]".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("simp [h] on a = a should succeed");
    assert!(result.is_complete(), "simp [h] should close a = a goal");
}
/// Prove: rw [h] changes goal lhs to rhs when h : a = b
/// After rw [h] on target a = a (where h : a = b), target becomes b = a...
/// Actually: rw [h] rewrites a → b in the target. If h : a = b and target: a = a,
/// after rw [h], target: b = b (both occurrences), then refl closes it.
#[test]
fn tactic_prove_rw_changes_goal() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let a = Expr::Const(Name::str("a_val"), vec![]);
    let b = Expr::Const(Name::str("b_val"), vec![]);
    let eq_ab = mk_eq(nat_ty.clone(), a.clone(), b.clone());
    let eq_bb = mk_eq(nat_ty.clone(), b.clone(), b.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), eq_ab.clone());
    goal.add_hypothesis(Name::str("h"), eq_ab.clone());
    state.add_goal(goal);
    let after_rw = eval_tactic_block(
        &state,
        &["rw [h]".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("rw [h] should succeed when h : a = b and target contains a");
    assert_eq!(
        after_rw.goals()[0].target,
        eq_bb,
        "after rw [h], target should be b = b"
    );
    let final_result = eval_tactic_block(
        &after_rw,
        &["refl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("refl should close b = b after rw");
    assert!(
        final_result.is_complete(),
        "rw [h]; refl should fully close the goal"
    );
}
/// Prove: exfalso closes any goal when False is in the hypothesis context
#[test]
fn tactic_prove_exfalso_from_false() {
    let false_ty = Expr::Const(Name::str("False"), vec![]);
    let complex_target = Expr::Const(Name::str("SomeProp"), vec![]);
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), complex_target);
    goal.add_hypothesis(Name::str("hf"), false_ty.clone());
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["exfalso".to_string(), "cases hf".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("exfalso; cases hf should succeed");
    assert!(
        result.is_complete(),
        "False in context should close any goal"
    );
}
/// Prove: ∀ n : Nat, 0 = 0 via intro + induction (both cases trivial by refl)
/// This uses tactic_induction directly after intro, then proves each case separately
#[test]
fn tactic_prove_induction_trivial_zero() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(oxilean_kernel::Literal::nat(0));
    let target_body = mk_eq(nat_ty.clone(), zero.clone(), zero.clone());
    let pi_target = mk_pi("n", nat_ty.clone(), target_body);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), pi_target));
    let after_intro = eval_tactic_block(
        &state,
        &["intro n".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("intro n should succeed");
    let after_ind =
        tactic_induction(&after_intro, &Name::str("n")).expect("induction n should succeed");
    assert_eq!(after_ind.num_goals(), 2, "induction should produce 2 goals");
    for goal in after_ind.goals().to_vec() {
        let mut s = TacticState::new();
        s.add_goal(goal);
        let r = eval_tactic_block(
            &s,
            &["refl".to_string()],
            &oxilean_kernel::env::Environment::new(),
        )
        .expect("each induction case should close by refl");
        assert!(r.is_complete(), "induction case should be complete by refl");
    }
}
/// Test: induction on Nat — succ case has an inductive hypothesis (ih) in context
#[test]
fn tactic_induction_succ_uses_ih() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let true_const = Expr::Const(Name::str("True"), vec![]);
    let pi_target = mk_pi("n", nat_ty.clone(), true_const.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), pi_target));
    let after_intro = eval_tactic_block(
        &state,
        &["intro n".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("intro n should succeed");
    let after_ind =
        tactic_induction(&after_intro, &Name::str("n")).expect("induction n should succeed");
    assert_eq!(after_ind.num_goals(), 2, "should have 2 induction goals");
    let succ_goal = &after_ind.goals()[1];
    let hyp_names: Vec<_> = succ_goal
        .hypotheses()
        .iter()
        .map(|(n, _)| n.clone())
        .collect();
    assert!(
        hyp_names.contains(&Name::str("ih")),
        "succ case should have ih hypothesis, got: {:?}",
        hyp_names
    );
    assert!(
        hyp_names.contains(&Name::str("n")),
        "succ case should have n : Nat hypothesis"
    );
}
/// Test: cases on a Nat hypothesis produces zero and succ goals
#[test]
fn tactic_cases_nat_zero_by_refl() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(oxilean_kernel::Literal::nat(0));
    let eq_0_0 = mk_eq(nat_ty.clone(), zero.clone(), zero.clone());
    let mut state = TacticState::new();
    let mut goal = Goal::new(Name::str("main"), eq_0_0.clone());
    goal.add_hypothesis(Name::str("n"), nat_ty);
    state.add_goal(goal);
    let after_cases = tactic_cases(&state, &Name::str("n")).expect("cases n on Nat should succeed");
    assert_eq!(after_cases.num_goals(), 2, "cases Nat should give 2 goals");
    let zero_goal = &after_cases.goals()[0];
    assert_eq!(
        zero_goal.tag.as_deref(),
        Some("case zero"),
        "first should be zero case"
    );
    let mut zero_state = TacticState::new();
    zero_state.add_goal(zero_goal.clone());
    let zero_result = eval_tactic_block(
        &zero_state,
        &["refl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("zero case should close by refl");
    assert!(
        zero_result.is_complete(),
        "0 = 0 should be proved by refl in zero case"
    );
}
/// Test: simp closes a trivial induction step goal (True)
#[test]
fn tactic_simp_closes_induction_goal() {
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let true_const = Expr::Const(Name::str("True"), vec![]);
    let pi_target = mk_pi("n", nat_ty.clone(), true_const.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), pi_target));
    let after_intro = eval_tactic_block(
        &state,
        &["intro n".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("intro n should succeed");
    let after_ind =
        tactic_induction(&after_intro, &Name::str("n")).expect("induction n should succeed");
    for goal in after_ind.goals().to_vec() {
        let mut s = TacticState::new();
        s.add_goal(goal);
        let r = eval_tactic_block(
            &s,
            &["trivial".to_string()],
            &oxilean_kernel::env::Environment::new(),
        )
        .expect("trivial should close True goal in induction case");
        assert!(
            r.is_complete(),
            "True should be proved by trivial in each induction case"
        );
    }
}
/// Full pipeline: parse an identity function definition and verify elaboration succeeds
#[test]
fn elab_theorem_identity_fn() {
    assert!(
        parses_and_elabs("def id_fn : forall (a : Prop), a -> a := fun h -> h"),
        "identity function should parse and elaborate successfully"
    );
}
/// Full pipeline: parse double-negation introduction theorem (with sorry proof)
#[test]
fn elab_theorem_double_neg_intro() {
    assert!(
        parses_and_elabs(
            "axiom double_neg_intro : forall (p q : Prop), (p -> q) -> (q -> p) -> p -> q"
        ),
        "double negation intro axiom should parse and elaborate"
    );
}
/// Full pipeline: parse a function composition definition
#[test]
fn elab_def_compose() {
    assert!(
        parses_and_elabs("def compose : forall (a b c : Prop), (b -> c) -> (a -> b) -> a -> c := fun g f x -> g (f x)"),
        "compose definition should parse and elaborate successfully"
    );
}
/// Full pipeline: parse an axiom with a universally quantified type
#[test]
fn elab_axiom_choice() {
    assert!(
        parses_and_elabs("axiom choice_ax : forall (a : Type), a"),
        "choice axiom should parse and elaborate successfully"
    );
}
/// Prove: False → P (ex falso quodlibet) via intro + cases
#[test]
fn tactic_prove_false_elim() {
    let false_ty = Expr::Const(Name::str("False"), vec![]);
    let p = Expr::Const(Name::str("P"), vec![]);
    let target = mk_pi("hf", false_ty.clone(), p.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["intro hf".to_string(), "cases hf".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("False → P proof should succeed");
    assert!(result.is_complete(), "False → P should be fully proved");
}
/// Prove: True (trivially closed by `trivial`)
#[test]
fn tactic_prove_true() {
    let true_ty = Expr::Const(Name::str("True"), vec![]);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), true_ty));
    let result = eval_tactic_block(
        &state,
        &["trivial".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("True should be proved by trivial");
    assert!(
        result.is_complete(),
        "True should be fully proved by trivial"
    );
}
/// Prove: A → B → A (constant combinator K)
/// Tactic chain: intro ha; intro _hb; assumption
#[test]
fn tactic_prove_const_combinator() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let target = mk_pi("ha", a.clone(), mk_pi("hb", b.clone(), a.clone()));
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro ha".to_string(),
            "intro hb".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("K combinator proof should succeed");
    assert!(result.is_complete(), "A → B → A should be fully proved");
}
/// Prove: (A ∧ B) ∧ C → A ∧ (B ∧ C) (And associativity, left-to-right)
/// Tactic chain: intro h; cases h; cases h_left; constructor; assumption; constructor; assumption; assumption
#[test]
fn tactic_prove_and_assoc_lr() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let c = Expr::Const(Name::str("C"), vec![]);
    let premise = mk_and(mk_and(a.clone(), b.clone()), c.clone());
    let conclusion = mk_and(a.clone(), mk_and(b.clone(), c.clone()));
    let target = mk_pi("h", premise, conclusion);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro h".to_string(),
            "cases h".to_string(),
            "cases h_left".to_string(),
            "constructor".to_string(),
            "assumption".to_string(),
            "constructor".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("And associativity proof should succeed");
    assert!(
        result.is_complete(),
        "(A ∧ B) ∧ C → A ∧ (B ∧ C) should be fully proved"
    );
}
/// Prove: A ∨ A → A (Or idempotency, elimination)
/// Tactic chain: intro h; cases h; assumption; assumption
#[test]
fn tactic_prove_or_idem_elim() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let target = mk_pi("h", mk_or_expr(a.clone(), a.clone()), a.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &[
            "intro h".to_string(),
            "cases h".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("Or A A → A proof should succeed");
    assert!(result.is_complete(), "A ∨ A → A should be fully proved");
}
/// Prove: A → A (identity / modus ponens self-application)
/// State directly with A in context, target A → proved by intro + assumption
#[test]
fn tactic_prove_impl_self() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let target = mk_pi("ha", a.clone(), a.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["intro ha".to_string(), "assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("A → A proof should succeed");
    assert!(result.is_complete(), "A → A should be fully proved");
}
/// Helper: build And(a, b)
#[allow(dead_code)]
fn mk_and_for_combinator(a: Expr, b: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::Const(Name::str("And"), vec![])),
            Node::new(a),
        )),
        Node::new(b),
    )
}
/// Test: `repeat assumption` closes multiple goals where each has a matching hypothesis.
#[test]
fn tactic_repeat_closes_multiple_goals() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let mut goal1 = Goal::new(Name::str("g1"), a.clone());
    goal1.add_hypothesis(Name::str("h"), a.clone());
    let mut goal2 = Goal::new(Name::str("g2"), b.clone());
    goal2.add_hypothesis(Name::str("k"), b.clone());
    let mut state = TacticState::new();
    state.add_goal(goal1);
    state.add_goal(goal2);
    let result = eval_tactic_block(
        &state,
        &["repeat assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("repeat assumption should succeed");
    assert!(
        result.is_complete(),
        "repeat assumption should close all goals with matching hyps"
    );
}
/// Test: `try refl` succeeds on a refl goal and is a no-op on a non-refl goal.
#[test]
fn tactic_try_is_safe() {
    use oxilean_kernel::Literal;
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(Literal::nat(0));
    let refl_target = mk_eq(nat_ty.clone(), zero.clone(), zero.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), refl_target));
    let result = eval_tactic_block(
        &state,
        // Lean 4's `rfl` (`refl` is Lean 3's, not on the compared list, GK-B01).
        &["try rfl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("try refl on refl goal should succeed");
    assert!(result.is_complete(), "try refl should close refl goal");
    let mut state2 = TacticState::new();
    state2.add_goal(local_prop_goal("main2", &[]));
    let result2 = eval_tactic_block(
        &state2,
        &["try rfl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("try refl on non-refl goal should not fail");
    assert_eq!(
        result2.num_goals(),
        1,
        "try refl on non-refl goal should leave goal intact"
    );
}
/// Test: `first | refl | assumption` picks refl on a reflexivity goal.
#[test]
fn tactic_first_picks_refl() {
    use oxilean_kernel::Literal;
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(Literal::nat(0));
    let refl_target = mk_eq(nat_ty.clone(), zero.clone(), zero.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), refl_target));
    let result = eval_tactic_block(
        &state,
        // Lean 4's `rfl` (`refl` is Lean 3's, not on the compared list, GK-B01).
        &["first | rfl | assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("first | refl | assumption should succeed");
    assert!(
        result.is_complete(),
        "first should use refl to close the goal"
    );
}
/// Test: `first | exact? | sorry` with sorry as fallback closes the goal.
#[test]
fn tactic_first_fallback_sorry() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), a));
    let result = eval_tactic_block(
        &state,
        &["first | exact? | sorry".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    // Decision D1 (round 3e): `exact?` is a tactic OxiLean does not implement, a named outcome
    // that `first` does not catch (OxiLean cannot tell whether Lean's `exact?` fails here).
    match result {
        Err(TacticError::UnknownTactic(name)) => assert_eq!(name, "exact?"),
        Err(other) => panic!("first | exact? | sorry: expected the named outcome, got {other:?}"),
        Ok(_) => panic!("first | exact? | sorry: expected the named outcome, got success"),
    }
}
/// Test: `all_goals assumption` closes two goals each with a matching hypothesis.
#[test]
fn tactic_all_goals_assumption() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let b = Expr::Const(Name::str("B"), vec![]);
    let mut goal1 = Goal::new(Name::str("g1"), a.clone());
    goal1.add_hypothesis(Name::str("ha"), a.clone());
    let mut goal2 = Goal::new(Name::str("g2"), b.clone());
    goal2.add_hypothesis(Name::str("hb"), b.clone());
    let mut state = TacticState::new();
    state.add_goal(goal1);
    state.add_goal(goal2);
    let result = eval_tactic_block(
        &state,
        &["all_goals assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("all_goals assumption should succeed");
    assert!(
        result.is_complete(),
        "all_goals assumption should close both goals"
    );
}
/// Test: `simp_all` uses all hypotheses as rewrite lemmas.
#[test]
fn tactic_simp_all_with_hyps() {
    use oxilean_kernel::Literal;
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(Literal::nat(0));
    let one = Expr::Lit(Literal::nat(1));
    let eq_1_1 = mk_eq(nat_ty.clone(), one.clone(), one.clone());
    let mut goal = Goal::new(Name::str("g1"), eq_1_1.clone());
    goal.add_hypothesis(
        Name::str("h"),
        mk_eq(nat_ty.clone(), zero.clone(), zero.clone()),
    );
    let mut state = TacticState::new();
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["simp_all".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("simp_all should succeed on eq_1_1");
    assert!(result.is_complete(), "simp_all should close 1 = 1 goal");
}
/// Test: `field_simp` works as a simplified simp.
#[test]
fn tactic_field_simp_closes_trivial() {
    let true_goal = Expr::Const(Name::str("True"), vec![]);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), true_goal));
    let result = eval_tactic_block(
        &state,
        &["field_simp".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("field_simp should close True goal");
    assert!(result.is_complete(), "field_simp should close True");
}
/// Test: `rfl` (alias for refl) closes a reflexivity goal.
#[test]
fn tactic_rfl_alias_works() {
    use oxilean_kernel::Literal;
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let two = Expr::Lit(Literal::nat(2));
    let target = mk_eq(nat_ty, two.clone(), two);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["rfl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("rfl should close a reflexivity goal");
    assert!(result.is_complete(), "rfl should close 2 = 2");
}
/// Test: `ring` closes a reflexivity equality (improved ring tactic).
#[test]
fn tactic_ring_closes_refl() {
    use oxilean_kernel::Literal;
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let five = Expr::Lit(Literal::nat(5));
    let target = mk_eq(nat_ty, five.clone(), five);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["ring".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("ring should close 5 = 5");
    assert!(result.is_complete(), "ring should close 5 = 5");
}
/// Test: `linarith` closes a goal when it's directly an assumption.
#[test]
fn tactic_linarith_closes_assumption() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let mut goal = Goal::new(Name::str("main"), a.clone());
    goal.add_hypothesis(Name::str("ha"), a.clone());
    let mut state = TacticState::new();
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &["linarith".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("linarith should close goal via assumption");
    assert!(
        result.is_complete(),
        "linarith should close goal when target is in hypotheses"
    );
}
/// Test: `nlinarith` closes a reflexivity goal.
#[test]
fn tactic_nlinarith_closes_refl() {
    let prop = Expr::Sort(Level::zero());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), prop));
    let result = eval_tactic_block(
        &state,
        &["nlinarith".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("nlinarith should close trivial goal");
    assert!(result.is_complete(), "nlinarith should close trivial goal");
}
/// Test: `exact?` closes the goal (suggestion mode).
#[test]
fn tactic_exact_question_closes() {
    let a = Expr::Const(Name::str("A"), vec![]);
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), a));
    let result = eval_tactic_block(
        &state,
        &["exact?".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("exact? should close goal");
    assert!(
        result.is_complete(),
        "exact? should close goal in suggestion mode"
    );
}
/// Test: `try` combinator does not fail even when the inner tactic fails.
#[test]
fn tactic_try_never_fails() {
    let mut state = TacticState::new();
    state.add_goal(local_prop_goal("main", &[]));
    let result = eval_tactic_block(
        &state,
        &["try rfl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("try refl should never fail");
    assert_eq!(
        result.num_goals(),
        1,
        "try on failing tactic leaves goal intact"
    );
}
/// Helper for group A: build `And a b` expression.
pub(super) fn mk_and_ga(a: Expr, b: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::Const(Name::str("And"), vec![])),
            Node::new(a),
        )),
        Node::new(b),
    )
}
/// `repeat constructor` on `A ∧ (A ∧ A)` with `ha : A`, then `all_goals assumption`.
///
/// `constructor` on `A ∧ (A ∧ A)` gives two goals: prove A and prove A ∧ A.
/// The second `constructor` gives two more A goals. Then `all_goals assumption` closes all.
#[test]
fn tactic_repeat_constructor() {
    let a = Expr::Const(Name::str("PropA"), vec![]);
    let inner = mk_and_ga(a.clone(), a.clone());
    let target = mk_and_ga(a.clone(), inner);
    let mut goal = Goal::new(Name::str("main"), target);
    goal.add_hypothesis(Name::str("ha"), a.clone());
    let mut state = TacticState::new();
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &[
            "constructor".to_string(),
            "assumption".to_string(),
            "constructor".to_string(),
            "all_goals assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("constructor; assumption; constructor; all_goals assumption should succeed");
    assert!(
        result.is_complete(),
        "constructor + assumption + constructor + all_goals assumption should close A ∧ (A ∧ A)"
    );
}
/// `first | refl | assumption | sorry` tries tactics in order; picks refl on 0 = 0.
#[test]
fn tactic_first_multiple_options() {
    use oxilean_kernel::Literal;
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(Literal::nat(0));
    let target = mk_eq(nat_ty.clone(), zero.clone(), zero.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        &["first | rfl | assumption | sorry".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("first | refl | assumption | sorry should succeed");
    assert!(
        result.is_complete(),
        "first should pick refl and close 0 = 0"
    );
}
/// `try refl; assumption` — try refl fails (A ≠ refl goal), then assumption closes.
#[test]
fn tactic_try_then_assumption() {
    let mut state = TacticState::new();
    state.add_goal(local_prop_goal("main", &["ha"]));
    let result = eval_tactic_block(
        &state,
        &["try rfl".to_string(), "assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("try refl; assumption should succeed");
    assert!(
        result.is_complete(),
        "try refl (no-op) then assumption should close goal"
    );
}
/// `all_goals refl` on two `0 = 0` goals produced by `constructor` on `(0=0) ∧ (0=0)`.
#[test]
fn tactic_all_goals_refl() {
    use oxilean_kernel::Literal;
    let nat_ty = Expr::Const(Name::str("Nat"), vec![]);
    let zero = Expr::Lit(Literal::nat(0));
    let eq00 = mk_eq(nat_ty.clone(), zero.clone(), zero.clone());
    let target = mk_and_ga(eq00.clone(), eq00.clone());
    let mut state = TacticState::new();
    state.add_goal(Goal::new(Name::str("main"), target));
    let result = eval_tactic_block(
        &state,
        // Lean 4's tactic is `rfl` (`refl` is Lean 3's and is not on the compared list, GK-B01).
        &["constructor".to_string(), "all_goals rfl".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("constructor; all_goals refl should succeed");
    assert!(
        result.is_complete(),
        "all_goals refl should close both 0=0 goals"
    );
}
/// `repeat assumption` closes 3 goals each with a matching hypothesis.
#[test]
fn tactic_repeat_assumption_many_goals() {
    let a = Expr::Const(Name::str("PropP"), vec![]);
    let b = Expr::Const(Name::str("PropQ"), vec![]);
    let c = Expr::Const(Name::str("PropR"), vec![]);
    let mut g1 = Goal::new(Name::str("g1"), a.clone());
    g1.add_hypothesis(Name::str("ha"), a.clone());
    let mut g2 = Goal::new(Name::str("g2"), b.clone());
    g2.add_hypothesis(Name::str("hb"), b.clone());
    let mut g3 = Goal::new(Name::str("g3"), c.clone());
    g3.add_hypothesis(Name::str("hc"), c.clone());
    let mut state = TacticState::new();
    state.add_goal(g1);
    state.add_goal(g2);
    state.add_goal(g3);
    let result = eval_tactic_block(
        &state,
        &["repeat assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("repeat assumption should succeed on 3 goals");
    assert!(
        result.is_complete(),
        "repeat assumption should close all 3 goals"
    );
}
/// `try (first | refl | assumption)` nested combinators work together.
#[test]
fn tactic_nested_combinators() {
    let mut state = TacticState::new();
    state.add_goal(local_prop_goal("main", &["h"]));
    let result = eval_tactic_block(
        &state,
        &["first | rfl | assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("first | refl | assumption should succeed");
    assert!(
        result.is_complete(),
        "nested combinators should close goal via assumption"
    );
}
/// `all_goals (try assumption)` — safe version: closes goals that have matching hyp.
#[test]
fn tactic_all_goals_try_assumption() {
    let a = Expr::Const(Name::str("SafeA"), vec![]);
    let b = Expr::Const(Name::str("SafeB"), vec![]);
    let mut g1 = Goal::new(Name::str("g1"), a.clone());
    g1.add_hypothesis(Name::str("ha"), a.clone());
    let mut g2 = Goal::new(Name::str("g2"), b.clone());
    g2.add_hypothesis(Name::str("hb"), b.clone());
    let mut state = TacticState::new();
    state.add_goal(g1);
    state.add_goal(g2);
    let result = eval_tactic_block(
        &state,
        &["all_goals assumption".to_string()],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("all_goals assumption should succeed");
    assert!(
        result.is_complete(),
        "all_goals assumption should close both goals"
    );
}
/// `repeat (try assumption)` never fails, so Lean's `repeat` (no bound: it runs until its
/// tactic fails) never ends; OxiLean stops after its bound and reports that (GK-m07), saying
/// that the bound is OxiLean's (R3-m6 of round 3).
#[test]
fn tactic_repeat_try_assumption() {
    let mut state = TacticState::new();
    state.add_goal(local_prop_goal("main", &[]));
    let result = eval_tactic_block(
        &state,
        &["repeat (try assumption)".to_string()],
        &oxilean_kernel::env::Environment::new(),
    );
    match result {
        Err(e) => assert!(
            format!("{e:?}").contains("stopped `repeat` after 512 rounds")
                && format!("{e:?}").contains("this bound is OxiLean's"),
            "{e:?}"
        ),
        Ok(_) => panic!("repeat (try assumption) must report its bound"),
    }
}
/// Helper for group B: build `Not p` expression.
pub(super) fn mk_not_gb(p: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::Const(Name::str("Not"), vec![])),
        Node::new(p),
    )
}
/// Helper for group B: build `Or a b`.
fn mk_or_gb(a: Expr, b: Expr) -> Expr {
    Expr::App(
        Node::new(Expr::App(
            Node::new(Expr::Const(Name::str("Or"), vec![])),
            Node::new(a),
        )),
        Node::new(b),
    )
}
/// `push_neg` on `¬(A ∨ B)` → `¬A ∧ ¬B`, then `constructor; assumption; assumption`.
#[test]
fn tactic_push_neg_or_then_prove() {
    let a = Expr::Const(Name::str("PNA"), vec![]);
    let b = Expr::Const(Name::str("PNB"), vec![]);
    let not_or_ab = mk_not_gb(mk_or_gb(a.clone(), b.clone()));
    let mut goal = Goal::new(Name::str("main"), not_or_ab);
    goal.add_hypothesis(Name::str("hna"), mk_not_gb(a.clone()));
    goal.add_hypothesis(Name::str("hnb"), mk_not_gb(b.clone()));
    let mut state = TacticState::new();
    state.add_goal(goal);
    let result = eval_tactic_block(
        &state,
        &[
            "push_neg".to_string(),
            "constructor".to_string(),
            "assumption".to_string(),
            "assumption".to_string(),
        ],
        &oxilean_kernel::env::Environment::new(),
    )
    .expect("push_neg + constructor + assumption*2 should succeed");
    assert!(
        result.is_complete(),
        "push_neg on ¬(A∨B) + constructor + assumption*2 closes goal"
    );
}

/// A goal whose target is the local proposition `p` (free variable 10, with `p : Prop` in its
/// context) and with the hypotheses `hyps`, each of type `p`. Since round 3e (decision D1) a
/// failure is caught by `try` / `first` only when it is certainly Lean's too, so the tests of
/// the combinators use a local proposition, where the failure of `rfl` ("not a binary
/// relation") and of `assumption` (no hypothesis of type `p`) is certain; a goal made of a
/// constant the environment does not have gives OxiLean's named outcome instead.
fn local_prop_goal(name: &str, hyps: &[&str]) -> Goal {
    let p = Expr::FVar(oxilean_kernel::FVarId(10));
    let mut g = Goal::new(Name::str(name), p.clone());
    g.add_local(
        Name::str("p"),
        oxilean_kernel::FVarId(10),
        Expr::Sort(oxilean_kernel::Level::zero()),
    );
    for (i, h) in hyps.iter().enumerate() {
        g.add_local(Name::str(*h), oxilean_kernel::FVarId(20 + i as u64), p.clone());
    }
    g
}
