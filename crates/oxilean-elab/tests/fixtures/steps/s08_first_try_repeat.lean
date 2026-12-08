-- Combinators: first, try, repeat, all_goals, any_goals.

theorem first_alt (p q : Prop) (hq : q) : p ∨ q := by
  first
  | exact Or.inl hq
  | exact Or.inr hq

theorem try_then (n : Nat) : n = n := by
  try contradiction
  rfl

theorem repeat_split (p q r : Prop) (hp : p) (hq : q) (hr : r) : p ∧ q ∧ r := by
  repeat (first | exact hp | exact hq | exact hr | constructor)

theorem all_goals_first (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  all_goals first | exact hp | exact hq

theorem any_goals_rfl (n : Nat) (p : Prop) (hp : p) : n = n ∧ p := by
  constructor
  any_goals rfl
  exact hp
