theorem pg1 (a : Prop) (h : a) (b : Prop) : b → b := by
  intro x
  trace_state
  exact x

theorem pg2 (p q : Prop) (h : p ∨ q) : q ∨ p := by
  cases h with
  | inl hp =>
    trace_state
    exact Or.inr hp
  | inr hq => exact Or.inl hq
