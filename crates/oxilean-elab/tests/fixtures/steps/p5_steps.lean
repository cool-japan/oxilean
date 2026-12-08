theorem s1 (p q r : Prop) : p → q → r → p ∧ r := by
  intro a b c
  exact ⟨a, c⟩

theorem s2 (p q : Prop) (h : p ∨ q) : q ∨ p := by
  cases h with
  | inl hp => exact Or.inr hp
  | inr hq => exact Or.inl hq

theorem s3 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  have h2 : q := hq
  constructor
  · exact hp
  · exact h2

theorem s4 (a b c : Prop) (h1 : a = b) (h2 : b = c) : a = c := by
  rw [h1, h2]
