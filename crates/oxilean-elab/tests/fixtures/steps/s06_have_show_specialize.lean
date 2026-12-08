-- have, show, specialize, and nested `have … := by` blocks.

theorem have_chain (p q r : Prop) (hpq : p → q) (hqr : q → r) (hp : p) : r := by
  have hq : q := hpq hp
  have hr : r := by
    apply hqr
    exact hq
  exact hr

theorem show_goal (n : Nat) : n + 0 = n := by
  show n = n
  rfl

theorem specialize_hyp (P : Nat → Prop) (h : ∀ n, P n) : P 3 := by
  specialize h 3
  exact h

theorem have_this (a b : Nat) (h : a ≤ b) : a < b + 1 := by
  have : b < b + 1 := Nat.lt_succ_self b
  exact Nat.lt_of_le_of_lt h this

theorem nested_have_by (p q : Prop) (hp : p) (hq : q) : (p ∧ q) ∧ (q ∧ p) := by
  have hpq : p ∧ q := by
    constructor
    · exact hp
    · exact hq
  exact ⟨hpq, hpq.2, hpq.1⟩
