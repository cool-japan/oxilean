@[simp] theorem h1 (p : Prop) : (p ∧ True) = (p ∧ True) := rfl

@[inline] def h2 (n : Nat) : Nat := n

@[reducible] def h3 : Type := Nat

@[simp, inline] def h4 (p : Prop) (hp : p) : p := hp

private theorem h5 (p : Prop) (hp : p) : p := hp

protected theorem Nat.h6 (n : Nat) : n = n := rfl

noncomputable def h7 (n : Nat) : Nat := n

example (p : Prop) (hp : p) : p := hp

example (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact hp
  · exact hq

example (p : Prop) (hp : p) : p ∧ p := ⟨hp, hpp⟩

abbrev h8 := Nat

opaque h9 : Nat

axiom h10 : ∀ p : Prop, p ∨ ¬p

theorem h11 (p : Prop) : p → p := by
  intro hp
  exact hp

theorem h12 (p : Prop) (hp : p) : p := by
  simp
  exact hp

theorem h13 (p q : Prop) (hp : p) : q := by
  exact hp

theorem h14 (p : Prop) : p := sorry

theorem h15 (p : Prop) (hp : p) : p := by
  sorry

def h16 : Nat := Nat.succ Nat.zero

#check h16

#check (h2 : Nat → Nat)

#eval h16

#print h16

#check h_missing

/-- A documented one. -/
@[simp] theorem h17 (p : Prop) (hp : p) : p ∨ p := Or.inl hp

instance h18 : Inhabited Nat := ⟨Nat.zero⟩

instance : Inhabited Prop := ⟨True⟩
