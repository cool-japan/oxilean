theorem a1 (p : Prop) (h : p) : p := h

private theorem a2 (p : Prop) (h : p) : p := h

protected theorem Foo.a3 (p : Prop) (h : p) : p := h

@[simp] theorem a4 (p : Prop) (h : p) : p := h

theorem a5 (p : Prop) (h : p) : p := id h

private theorem a6 (p : Prop) (h : p) : p := by
  exact h

/-- doc -/
theorem a7 (p : Prop) (h : p) : p := by
  exact h

theorem a8 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact hp
  -- a comment between bullets
  · exact hq

open Nat in
theorem a9 (p : Prop) (h : p) : p := h

noncomputable def a10 : Nat := 0

theorem a11 (p : Prop) (h : p) : p := by
  exact h  -- trailing comment
