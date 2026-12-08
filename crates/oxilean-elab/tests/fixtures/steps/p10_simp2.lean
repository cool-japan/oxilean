theorem g7 (p : Prop) (hp : p) : p := by
  simp

theorem g8 (p q : Prop) (h : p ∧ True) (hq : q) : q := by
  simp at h
  exact hq

theorem g9 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  simp only [hp, hq]
