-- Tactic-mode `calc`, `show … from` inside `exact`, and `by` blocks nested in terms inside tactics.

theorem calc_tactic (a b c : Nat) (h₁ : a ≤ b) (h₂ : b < c) : a < c := by
  calc a ≤ b := h₁
    _ < c := h₂

theorem nested_by_in_term (n : Nat) (h : n > 2) : n ≠ 0 ∧ n ≥ 1 := by
  exact ⟨by omega, by omega⟩

theorem refine_nested (p q : Prop) (hp : p) (hq : q) : p ∧ q ∧ p := by
  refine ⟨hp, ?_, by exact hp⟩
  exact hq

theorem show_from_tactic (n : Nat) : n + 0 = n := by
  exact show n = n from rfl
