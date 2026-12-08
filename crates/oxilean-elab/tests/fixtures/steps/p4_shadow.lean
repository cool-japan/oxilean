theorem t4 (p q : Prop) : p → q → p := by
  intro h
  intro h
  assumption

theorem t5 (p q : Prop) (hp : p) (hq : q) : (p ∧ q) ∧ p := by
  constructor
  constructor
  exact hp
  exact hq
  exact hp
