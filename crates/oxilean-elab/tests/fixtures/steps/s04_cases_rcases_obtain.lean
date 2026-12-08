-- Case analysis: cases, rcases, obtain, left/right, exists, contradiction, exfalso.

theorem or_swap_cases (p q : Prop) (h : p ∨ q) : q ∨ p := by
  cases h with
  | inl hp =>
    right
    exact hp
  | inr hq =>
    left
    exact hq

theorem and_swap_rcases (p q : Prop) (h : p ∧ q) : q ∧ p := by
  rcases h with ⟨hp, hq⟩
  exact ⟨hq, hp⟩

theorem exists_obtain (P : Nat → Prop) (h : ∃ n, P n ∧ n > 0) : ∃ m, P m := by
  obtain ⟨n, hn, _⟩ := h
  exists n

theorem false_elim_tac (p : Prop) (h : False) : p := by
  contradiction

theorem exfalso_absurd (p : Prop) (hp : p) (hnp : ¬p) : 1 = 2 := by
  exfalso
  exact hnp hp

theorem or_cases_plain (n : Nat) (h : n = 0 ∨ n = 1) : n ≤ 1 := by
  cases h
  · omega
  · omega
