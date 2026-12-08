theorem c1 (n : Nat) : n = 0 ∨ ∃ m, n = Nat.succ m := by
  cases n with
  | zero => exact Or.inl rfl
  | succ m => exact Or.inr ⟨m, rfl⟩

theorem c2 (n : Nat) (h : n = Nat.zero) : n = 0 := h

theorem c3 (n : Nat) (h : n = 0) : n = Nat.zero := h

theorem c4 : Nat.succ 0 = 1 := rfl

theorem c5 : (2 : Nat) = Nat.succ (Nat.succ Nat.zero) := rfl

theorem c6 (n : Nat) : n = n := by
  induction n with
  | zero => rfl
  | succ m ih => rfl

theorem c7 (a : Nat) (h : a = 0) : a = Nat.zero := by
  rw [h]

theorem c8 (n : Nat) (h : n = Nat.zero) : Nat.zero = n := by
  cases n with
  | zero => rfl
  | succ m => exact Nat.noConfusion h

theorem c9 (n : Nat) : Nat.succ n ≠ 0 := fun h => Nat.noConfusion h

theorem cw1 : Nat.succ 0 = 0 := rfl

theorem cw2 (n : Nat) : n = 0 := by
  cases n with
  | zero => rfl
  | succ m => rfl
