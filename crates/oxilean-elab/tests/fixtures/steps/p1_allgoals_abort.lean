theorem t1 (p q : Prop) (hp : p) (hq : q) : q ∧ (p ∧ p) := by
  constructor
  all_goals constructor
