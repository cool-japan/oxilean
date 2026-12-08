/-- A doc comment. -/
theorem dh1 (p : Prop) (hp : p) : p := hp

@[simp] theorem dh2 (p : Prop) : (p ∧ True) = (p ∧ True) := rfl

/-- Doc and attribute and modifier. -/
@[simp]
private theorem dh3 (p : Prop) (hp : p) : p := hp

@[reducible] def dh4 : Type := Nat

private def dh5 (n : Nat) : Nat := n

protected def Nat.dh6 (n : Nat) : Nat := n

noncomputable def dh7 (n : Nat) : Nat := n

@[inline] private noncomputable def dh8 (n : Nat) : Nat := n

@[reducible] abbrev dh9 := Nat

example : True := True.intro

/-- An example with a doc comment. -/
example (p : Prop) (hp : p) : p := by
  exact hp

unsafe def dh11 (n : Nat) : Nat := n

set_option pp.all true in
theorem dh12 (p : Prop) (hp : p) : p := hp

open Nat in
theorem dh13 (n : Nat) : succ n = succ n := rfl

@[simp] theorem dh14 (p q : Prop) (hp : p) : q := hp

example (p q : Prop) (hp : p) : q := hp
