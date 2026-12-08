theorem and_comm' (p q : Prop) : p ∧ q → q ∧ p := by
  intro h
  constructor
  · exact h.2
  · exact h.1

theorem or_comm' (p q : Prop) : p ∨ q → q ∨ p := by
  intro h
  cases h with
  | inl hp => exact Or.inr hp
  | inr hq => exact Or.inl hq

theorem imp_trans' (p q r : Prop) (hpq : p → q) (hqr : q → r) : p → r := by
  intro hp
  apply hqr
  apply hpq
  exact hp

theorem demorgan (p q : Prop) : ¬(p ∨ q) → ¬p ∧ ¬q := by
  intro h
  constructor
  · intro hp
    exact h (Or.inl hp)
  · intro hq
    exact h (Or.inr hq)

theorem and_assoc' (p q r : Prop) : (p ∧ q) ∧ r → p ∧ (q ∧ r) := by
  intro ⟨⟨hp, hq⟩, hr⟩
  exact ⟨hp, hq, hr⟩

theorem iff_swap (p q : Prop) (h : p ↔ q) : q ↔ p := by
  constructor
  · exact h.mpr
  · exact h.mp

theorem modus (p q : Prop) (hp : p) (hpq : p → q) : q := by
  have hq : q := hpq hp
  exact hq

theorem contra (p q : Prop) (hp : p) (hnp : ¬p) : q := by
  exact absurd hp hnp

theorem ex_true : ∃ (x : Prop), x := by
  exact ⟨True, trivial⟩

def idfun (α : Type) (a : α) : α := a

theorem idfun_eq (α : Type) (a : α) : idfun α a = a := by
  rfl

theorem bool_cases (b : Bool) : b = true ∨ b = false := by
  cases b
  · right
    rfl
  · left
    rfl

theorem nat_cases (n : Nat) : n = 0 ∨ ∃ (m : Nat), n = Nat.succ m := by
  cases n with
  | zero => left; rfl
  | succ m => right; exact ⟨m, rfl⟩
