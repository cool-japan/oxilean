theorem rp2 (p q : Prop) (hp : p) (hq : q) : p ∧ q ∧ p := by
  repeat constructor
  all_goals assumption
