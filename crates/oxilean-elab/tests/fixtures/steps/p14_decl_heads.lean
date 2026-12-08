-- Every way a declaration can begin, each followed by a tactic block whose tactics stand on the
-- lines below `by` (Lean's saved position is the first column of the whole command).

@[simp] theorem h1 : True ∧ True := by
  constructor
  · exact True.intro
  · exact True.intro

@[simp]
theorem h2 : True ∧ True := by
  constructor
  · exact True.intro
  · exact True.intro

/-- A doc comment before the attribute. -/
@[simp] theorem h3 : True ∧ True := by
  exact ⟨True.intro, True.intro⟩

/-- A doc comment, the attribute on its own line. -/
@[simp]
theorem h4 : True ∧ True := by
  exact ⟨True.intro, True.intro⟩

@[simp, reducible] def h5 : Nat := by
  exact 5

private theorem h6 (p : Prop) (hp : p) : p := by
  exact hp

namespace Ns

protected theorem h7 (p : Prop) (hp : p) : p := by
  exact hp

/-- Doc, attribute and modifier. -/
@[simp] protected theorem h8 : True ∧ True := by
  constructor
  · exact True.intro
  · exact True.intro

end Ns

noncomputable def h9 : Nat := by
  exact 9

unsafe def h10 : Nat := by
  exact 10

partial def h11 (n : Nat) : Nat := by
  exact n

@[simp] private theorem h12 : True ∧ True := by
  exact ⟨True.intro, True.intro⟩

@[reducible] private noncomputable def h13 : Nat := by
  exact 13

@[simp] theorem h14 : True ∧ True := by constructor
                                        · exact True.intro
                                        · exact True.intro

@[simp] theorem h15 : True ∧ True := And.intro (by
    exact True.intro) True.intro

@[deprecated "use h25" (since := "2026-01-01")]
theorem h16 (p : Prop) (hp : p) : True → p := fun _h => by
  exact hp

@[reducible] instance h17 : Inhabited Nat := by
  exact ⟨17⟩

/-- An instance with a doc comment. -/
instance h18 : Inhabited Bool := by
  exact ⟨true⟩

/-- An example with a doc comment. -/
example (p : Prop) (hp : p) : p := by
  exact hp

@[inline] abbrev h19 : Nat := by
  exact 19

open Nat in
@[simp] theorem h20 : True ∧ True := by
  exact ⟨True.intro, True.intro⟩

open Nat in @[simp] theorem h21 : True ∧ True := by
  exact ⟨True.intro, True.intro⟩

set_option maxHeartbeats 400000 in
@[simp] theorem h22 : True ∧ True := by
  exact ⟨True.intro, True.intro⟩

@[simp high] theorem h23 : True ∧ True := by
  exact ⟨True.intro, True.intro⟩

@[local simp] theorem h24 : True ∧ True := by
  exact ⟨True.intro, True.intro⟩

theorem h25 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  exact ⟨hp, hq⟩
