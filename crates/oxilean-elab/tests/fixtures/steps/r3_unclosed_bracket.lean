theorem a (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact (hp
  · exact hq

/-- doc of b -/
theorem b : True := trivial

theorem c (p : Prop) (hp : p) : p := by
  exact (id (hp
theorem d (p : Prop) (hp : p) : p := by
  exact hp
