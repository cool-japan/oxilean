theorem pg1 (a : Prop) (h : a) (b : Prop) : b → b := by
  intro x
  exact x

theorem pg2 (p q : Prop) (h : p ∨ q) : q ∨ p := by
  cases h with
  | inl hp =>
    exact Or.inr hp
  | inr hq => exact Or.inl hq
