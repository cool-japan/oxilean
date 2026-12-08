theorem s01 : ∃ n : Nat, n = n := ⟨0, rfl⟩

theorem s02 (p : Prop) : p → p := fun h ↦ h

theorem s03 (p q : Prop) (hp : p) (hq : q) : p ∧ q :=
  have h1 : p := hp
  ⟨h1, hq⟩

def s04 (a : Nat) : Nat :=
  let b := a
  b

theorem s05 : ∀ p : Prop, p → p := fun _ h => h

theorem s06 (p q : Prop) : p ∧ q → q
  | ⟨_, hq⟩ => hq

theorem s07 (p : Prop) (h : p) : p := by exact h

theorem s08 {p : Prop} (h : p) : p := h

theorem s09 (p : Prop) : p → p := by
  intro h; exact h

theorem s10 (p q : Prop) (h : p ∧ q) : q := h.2

theorem s11 (p q : Prop) (h : p ∧ q) : q := by
  obtain ⟨-, hq⟩ := h
  exact hq

theorem s12 (α : Type) (a : α) : a = a := Eq.refl a

theorem s13 (p : Prop) (h : p) : p := by
  show p
  exact h

theorem s14 (p q : Prop) : p → q → p := fun hp _ => hp

example (p : Prop) (h : p) : p := h

theorem s16 (p q : Prop) (h : p ∧ q) : p := by
  have ⟨hp, _⟩ := h
  exact hp

theorem s17 (f : Nat → Nat) (a b : Nat) (h : a = b) : f a = f b := by
  rw [h]

theorem s18 (p : Prop) (h : p) : p := by
  first | exact h | rfl

theorem s19 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  refine ⟨?_, ?_⟩ <;> assumption

theorem s20 (p q : Prop) (hp : p) (hq : q) : p ∧ q := ⟨hp, hq⟩

theorem s21 (p : Prop) (h : ¬¬p) (em : p ∨ ¬p) : p := by
  cases em with
  | inl hp => exact hp
  | inr hn => exact absurd hn h

theorem s22 (p q : Prop) (h : p → q) (hn : ¬q) : ¬p := by
  intro hp
  exact hn (h hp)

theorem s23 (p q : Prop) (h : p → q) (hn : ¬q) : ¬p :=
  fun hp => hn (h hp)

theorem s24 (xs : List Nat) : xs = xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih => rfl
