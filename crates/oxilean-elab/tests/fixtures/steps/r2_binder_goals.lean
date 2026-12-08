theorem refine_exists : ∃ n : Nat, n = n := by
  refine ⟨0, ?_⟩
  rfl

theorem apply_exists : ∃ n : Nat, n = n := by
  apply Exists.intro 0
  rfl

theorem constructor_exists : ∃ n : Nat, n = n := by
  constructor
  case h => rfl
  case w => exact 0

theorem exists_right (q r : Nat → Prop) (h : r 0) : ∃ n, q n ∨ r n := by
  exists 0
  right
  exact h

theorem refine_and (p q : Prop) (hp : p) (hq : q) : (fun x => x ∧ q) p := by
  refine ⟨?_, hq⟩
  exact hp

theorem case_body_below (p q : Prop) (h : p ∨ q) : q ∨ p := by
  cases h
  case inl hp =>
    exact Or.inr hp
  case inr hq =>
    exact Or.inl hq

theorem next_body_below (p q : Prop) (h : p ∨ q) : q ∨ p := by
  cases h
  next hp =>
    exact Or.inr hp
  next hq =>
    exact Or.inl hq
