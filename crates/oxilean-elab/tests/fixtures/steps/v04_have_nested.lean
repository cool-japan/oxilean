-- have := by three levels deep, show, exact with nested by.

theorem have_three (p q r : Prop) (hp : p) (hpq : p → q) (hqr : q → r) : r := by
  have h1 : q := by
    have h2 : p ∧ q := by
      have h3 : q := by
        exact hpq hp
      exact ⟨hp, h3⟩
    exact h2.2
  show r
  exact hqr h1

theorem exact_nested_by (p q : Prop) (hp : p) (hq : q) : q ∧ p := by
  exact ⟨by exact hq, by exact hp⟩

theorem show_then (p q : Prop) (hq : q) : p → q := by
  intro _
  show q
  exact (by assumption)

theorem have_anon (p q : Prop) (hp : p) (h : p → q) : q := by
  have : q := h hp
  exact this
