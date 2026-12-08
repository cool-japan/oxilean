theorem rn1 (p : Prop) (hp : p) : p := by
  rfl

theorem rn2 (p q : Prop) (hp : p) : p ∧ q := by
  rfl

theorem rn3 (n : Nat) (P : Nat → Prop) : P n := by
  rfl

theorem rn4 (p : Prop) : p → p := by
  rfl

theorem rn5 : True := by
  rfl

theorem rn6 (p : Prop) (hp : p) : p := by
  first | rfl | assumption

theorem rn7 (p : Prop) (hp : p) (n : Nat) : n = n ∧ p := by
  constructor
  any_goals rfl
  exact hp

theorem rn8 (p : Prop) (hp : p) : p ∧ p := by
  rfl

theorem tc1 (p : Prop) (hp : p) : p := by
  contradiction
