-- calc in tactic mode, induction and cases with and without names, rcases patterns.

theorem calc_eq (a b c : Nat) (h1 : a = b) (h2 : b = c) : a = c := by
  calc a = b := h1
    _ = c := h2

theorem add_zero' (n : Nat) : n + 0 = n := by
  induction n with
  | zero => rfl
  | succ k ih => rfl

theorem zero_add' (n : Nat) : 0 + n = n := by
  induction n
  · rfl
  · rename_i k ih
    rw [Nat.add_succ, ih]

theorem cases_named (n : Nat) : n = 0 ∨ n ≠ 0 := by
  cases n with
  | zero => left; rfl
  | succ m => right; exact Nat.succ_ne_zero m

theorem cases_anon (b : Bool) : b = true ∨ b = false := by
  cases b
  · right; rfl
  · left; rfl

theorem rcases_deep (p q r s : Prop) (h : (p ∧ q) ∧ (r ∨ s)) : q ∧ (s ∨ r) := by
  rcases h with ⟨⟨_, hq⟩, hr | hs⟩
  · exact ⟨hq, Or.inr hr⟩
  · exact ⟨hq, Or.inl hs⟩

theorem list_len (xs : List Nat) : xs.length = xs.length := by
  cases xs with
  | nil => rfl
  | cons y ys => rfl
