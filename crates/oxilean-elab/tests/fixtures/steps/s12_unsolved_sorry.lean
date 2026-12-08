-- An unfinished proof (unsolved goals) and `sorry`.

theorem unfinished (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  exact hp

theorem with_sorry_tactic (n : Nat) : n * 0 = 0 ∧ n + 1 > n := by
  constructor
  · sorry
  · omega

theorem with_sorry_term (p : Prop) : p := sorry

theorem unfinished_bullet (p q : Prop) (hp : p) : p ∧ q := by
  constructor
  · exact hp
  · skip
