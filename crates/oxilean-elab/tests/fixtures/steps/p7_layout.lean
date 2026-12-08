theorem l1 (p : Prop) (hp : p) : p ∧ p := by constructor
  exact hp
  exact hp

theorem l2 (p : Prop) (hp : p) : p ∧ p := by
  constructor
  · exact hp
  exact hp

theorem l3 (p : Prop) (hp : p) : p ∧ p := by
  constructor <;>
  exact hp
