-- Basic tactics: intro, intros, exact, apply, refine, constructor, rfl.

theorem imp_trans (p q r : Prop) : (p → q) → (q → r) → p → r := by
  intro hpq hqr hp
  apply hqr
  apply hpq
  exact hp

theorem imp_self_intros (p q : Prop) : p → q → p := by
  intros
  assumption

theorem and_intro_refine (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  refine ⟨?_, ?_⟩
  exact hp
  exact hq

theorem iff_constructor (p q : Prop) (hpq : p → q) (hqp : q → p) : p ↔ q := by
  constructor
  exact hpq
  exact hqp

theorem eq_rfl_tac (n : Nat) : n + 0 = n := by
  rfl

example (α : Type) (x : α) : x = x := by
  rfl
