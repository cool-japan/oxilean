theorem z1 : Nat.zero = 0 := rfl

theorem z2 : (0 : Nat) = Nat.zero := rfl

theorem z3 : Nat.succ Nat.zero = 1 := rfl

theorem z4 : (2 : Nat) = Nat.succ (Nat.succ Nat.zero) := rfl

theorem z5 (n : Nat) : n = 0 ∨ n ≠ 0 := by
  cases n with
  | zero => exact Or.inl rfl
  | succ m => exact Or.inr (Nat.succ_ne_zero m)

theorem z6 (P : Nat → Prop) (h0 : P 0) (hs : ∀ n, P (Nat.succ n)) (n : Nat) : P n := by
  cases n with
  | zero => exact h0
  | succ m => exact hs m

theorem z7 (P : Nat → Prop) (h0 : P 0) (hs : ∀ n, P n → P (Nat.succ n)) (n : Nat) : P n := by
  induction n with
  | zero => exact h0
  | succ k ih => exact hs k ih

theorem z8 (n : Nat) (h : n = Nat.zero) : Nat.zero = n := by
  cases n with
  | zero => rfl
  | succ m => exact h.symm

theorem z9 : ∃ n : Nat, n = 0 := ⟨Nat.zero, rfl⟩

theorem z10 : ∃ n : Nat, Nat.succ n = 1 := ⟨0, rfl⟩

theorem z11 (n : Nat) (h : n = 0) : Nat.zero = n := by
  rw [h]

theorem z12 (f : Nat → Nat) (h : f 0 = 0) : f Nat.zero = Nat.zero := h

theorem z13 (n : Nat) : n = 0 ∨ ∃ k, n = Nat.succ k := by
  induction n with
  | zero => exact Or.inl rfl
  | succ k _ => exact Or.inr ⟨k, rfl⟩

theorem zw1 : (0 : Nat) = 1 := rfl

theorem zw2 : Nat.succ Nat.zero = 2 := rfl

theorem zw3 (n : Nat) : n = 0 := by
  cases n with
  | zero => rfl
  | succ m => rfl
