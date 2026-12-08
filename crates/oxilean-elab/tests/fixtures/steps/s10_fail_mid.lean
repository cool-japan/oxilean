-- One tactic fails in the middle of a block: Lean reports the error and the block's later state.

theorem fail_mid (p q r : Prop) (hp : p) (hq : q) (hr : r) : p ∧ q ∧ r := by
  constructor
  · exact hp
  constructor
  exact hp
  exact hr

theorem fail_then_more (n : Nat) (h : n > 0) : n ≠ 0 ∧ n ≥ 1 := by
  constructor
  · omega
  · apply Nat.le_refl
    omega
