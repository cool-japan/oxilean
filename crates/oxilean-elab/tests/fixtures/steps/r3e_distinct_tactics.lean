theorem a1 (p q r : Prop) (f : p → q) (hr : r) : r := by
  apply f

theorem a2 (p q : Prop) (f : p → q) (hp : p) : q := by
  apply f
  exact hp

theorem r1 (a b : Nat) : a = b := by
  rfl

theorem r2 (p q : Prop) : (p ∧ q) = (q ∧ p) := by
  rfl

theorem r3 (n : Nat) : n + 0 = n := by
  rfl

theorem s1 (p q r : Prop) (hq : q) (hr : r) : p := by
  assumption

theorem s2 (p q : Prop) (hp : p) (hq : q) : q := by
  assumption

theorem e1 (n : Nat) (h : n = n) : n = 1 := by
  exact h

theorem e2 (p q : Prop) (hp : p) : p ∨ q := by
  first | exact hp | exact Or.inl hp

theorem e3 (p q : Prop) (hq : q) : p ∧ q := by
  constructor
  exact hq
  exact hq
