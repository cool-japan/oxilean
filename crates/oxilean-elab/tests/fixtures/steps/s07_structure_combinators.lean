-- Structure: `;`, `<;>`, `·` focusing, `case` and `next`.

theorem semi_seq (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor; exact hp; exact hq

theorem all_sides (p : Prop) (hp : p) : p ∧ p ∧ p := by
  refine ⟨?_, ?_, ?_⟩ <;> exact hp

theorem bullets (p q r : Prop) (hp : p) (hq : q) (hr : r) : p ∧ (q ∧ r) := by
  constructor
  · exact hp
  · constructor
    · exact hq
    · exact hr

theorem case_tags (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  case right => exact hq
  case left => exact hp

theorem next_blocks (n : Nat) (h : n = 0 ∨ n = 2) : n % 2 = 0 := by
  cases h
  next h0 => simp [h0]
  next h2 => simp [h2]
