theorem g1 (p : Prop) (hp : p) : p ∧ True := by
  simp [hp]

theorem g2 (p q : Prop) (hq : q) : (p → q) ∧ True := by
  simp
  exact fun _ => hq

theorem g3 (p q : Prop) (h : p ∧ q) : q := by
  exact h.2

theorem g4 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  refine ⟨?_, hq⟩
  exact hp

theorem g5 (p q : Prop) (h : p ↔ q) (hq : q) : p := by
  rw [h]
  exact hq

theorem g6 (p : Prop) : ¬¬(p ∨ ¬p) := by
  intro h
  apply h
  right
  intro hp
  exact h (Or.inl hp)
