theorem sp1 (p q : Prop) (h : p → q) (hp : p) (hr : q → q) : q := by
  specialize h hp
  exact h

theorem sp2 (P Q : Nat → Prop) (Hq : Q 0 → Prop) (h : ∀ n, P n → Q n) (a : Nat) (ha : P a) (k : Nat) : Q a := by
  specialize h a ha
  exact h

theorem sp3 (P : Nat → Prop) (h : ∀ n, P n) (Z : P 0 → Prop) (z : Z (h 0)) : P 1 := by
  specialize h 1
  exact h

theorem sp4 (p q r : Prop) (hp : p) (hq : q) : (p → q → r) → r := by
  intro h
  have extra : q := hq
  specialize h hp extra
  exact h

theorem sp5 (P : Nat → Prop) (h : ∀ n, P n) (x y : Nat) : P x ∧ P y := by
  have hx := h x
  specialize h y
  exact ⟨hx, h⟩

theorem sp6 (P Q : Nat → Prop) (h : ∀ {n : Nat}, P n → Q n) (hp : P 3) (w : Nat) : Q 3 := by
  specialize h hp
  exact h

theorem sp7 (p q : Prop) (hp : p) (h : p → q) (hq2 : q → p) : p := by
  specialize hq2 (h hp)
  exact hq2

theorem sp8 (R : Nat → Nat → Prop) (h : ∀ a b, R a b) (m : Nat) (n : Nat) (t : m = n) : R n m := by
  specialize h n
  specialize h m
  exact h
