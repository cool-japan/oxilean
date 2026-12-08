-- Induction, simp, omega, rw and decide.

theorem zero_add_ind (n : Nat) : 0 + n = n := by
  induction n with
  | zero => rfl
  | succ k ih => rw [← Nat.add_assoc, ih]

theorem length_append_ind {α : Type} (xs ys : List α) :
    (xs ++ ys).length = xs.length + ys.length := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    simp only [List.cons_append, List.length_cons, ih]
    omega

theorem lin_arith (a b : Nat) (h : a < b) : a + 1 ≤ b := by
  omega

theorem rw_chain (a b c : Nat) (h₁ : a = b) (h₂ : b = c) : a = c := by
  rw [h₁, h₂]

theorem small_decide : 3 * 4 = 12 ∧ 7 ≠ 8 := by
  decide

theorem simp_hyp (p : Nat → Prop) (n : Nat) (h : p (n + 0)) : p n := by
  simp at h
  exact h
