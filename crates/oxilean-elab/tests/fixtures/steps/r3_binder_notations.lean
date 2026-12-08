theorem e1 : ∃ a b : Nat, a = b := ⟨0, 0, rfl⟩

theorem e2 (p : Nat → Nat → Prop) (h : ∃ a b, p a b) : ∃ b a, p a b := by
  obtain ⟨a, b, hab⟩ := h
  exact ⟨b, a, hab⟩

theorem e3 (p : Nat → Nat → Nat → Prop) (h : ∃ (a b : Nat) (c : Nat), p a b c) :
    ∃ c b a, p a b c := by
  obtain ⟨a, b, c, habc⟩ := h
  exact ⟨c, b, a, habc⟩

theorem e4 (q : Nat → Prop) (h : ∃ _ x : Nat, q x) : ∃ x, q x := by
  obtain ⟨w, x, hx⟩ := h
  exact ⟨x, hx⟩

theorem e5 (p : Nat → Nat → Prop) (h : exists a b, p a b) : exists a, exists b, p a b := h

theorem e6 (p : Nat → Prop) (h : ∃ x > 0, p x) : ∃ x, p x := by
  obtain ⟨x, _, hx⟩ := h
  exact ⟨x, hx⟩

theorem e7 (p : Nat → Prop) (h : ∀ x ≤ 3, p x) : p 2 := h 2 (by decide)

theorem e8 (p : Nat → Nat → Nat → Prop) (h : ∀ a (b : Nat) {c : Nat}, p a b c) : p 1 2 3 := h 1 2

theorem e9 (p : Nat → Nat → Prop) (h : ∀ a b : Nat, p a b) : ∀ b a, p a b := fun b a => h a b

theorem e10 (p q : Prop) (h : ∃ (_ : p) (_ : q), True) : p ∧ q := by
  obtain ⟨hp, hq, _⟩ := h
  exact ⟨hp, hq⟩

def e11 : Σ n : Nat, Fin (n + 1) := ⟨0, 0⟩

def e12 : Σ' (n : Nat) (m : Nat), n = m := ⟨1, 1, rfl⟩

def e13 : (n : Nat) × Fin (n + 1) := ⟨2, 1⟩

theorem e14 (p : Nat → Nat → Prop) (h : ∃ a, ∃ b, p a b) : ∃ a b, p a b := h

theorem e15 (s : List Nat) (h : ∃ x ∈ s, x = 1) : ∃ x, x ∈ s := by
  obtain ⟨x, hx, _⟩ := h
  exact ⟨x, hx⟩
