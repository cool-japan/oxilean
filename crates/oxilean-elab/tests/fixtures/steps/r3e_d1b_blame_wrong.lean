theorem w1 (p q : Prop) (f : p → q) (hq : q) : q := f hq

theorem w2 (a b : Nat) (P : Nat → Prop) (ha : P a) : P b := ha

theorem w3 (p q : Prop) (hp : p) : p ∧ q := And.intro hp hp

theorem w4 (p : Prop) (hp : p) : p := hpp

theorem w5 (p q : Prop) (h : p ∧ q) : p := And.lefft h

theorem w6 (n : Nat) : Nat.succ n = Nat.succ n := Nat.succ_refl_missing n

open Or in
theorem w7 (p q : Prop) (hp : p) : p ∨ q := inll hp

theorem w8 (p q : Prop) (h : p ∧ q) : q := h.middle

theorem w9 (p q r : Prop) (hp : p) (hq : q) : p ∧ r := by
  constructor
  · exact hp
  · exact hq

theorem w10 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  exact hp

theorem w11 (a b : Nat) (P : Nat → Prop) (ha : P a) : P b := by
  exact ha

theorem w12 (p q : Prop) (hq : q) : p := by
  assumption

theorem w13 (p : Prop) (hp : p) : p := by
  exact hp
  exact hp

theorem w14 (p q : Prop) (hp : p) : q ∨ p := by
  left
  exact hp

theorem w15 (n : Nat) : n = Nat.zero := rfl

theorem good_between (p : Prop) (hp : p) : p ∨ p := Or.inr hp

theorem w16 (p q : Prop) (hpq : p → q) : q := by
  intro hp
  exact hpq hp

theorem w17 (p q : Prop) (h : p) : p ∧ q := by
  cases h with
  | intro a b => exact ⟨a, b⟩
