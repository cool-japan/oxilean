-- Combinator chains with failures inside.

theorem seq_chain (p q r : Prop) (hp : p) (hq : q) (hr : r) : (p ∧ q) ∧ r := by
  constructor <;> (try constructor) <;> assumption

theorem first_fails_inside (p q : Prop) (hq : q) : p ∨ q := by
  first
  | exact Or.inl hq
  | apply Or.inl; exact hq
  | apply Or.inr; exact hq

theorem try_fail_then (p : Prop) (hp : p) : p ∧ True := by
  try exact hp
  constructor
  try exact True.intro
  · exact hp
  · trivial

theorem repeat_constructor (a b c : Prop) (ha : a) (hb : b) (hc : c) : a ∧ b ∧ c := by
  repeat constructor
  all_goals assumption

theorem any_goals_some (n : Nat) (p : Prop) (hp : p) : p ∧ n = n ∧ p := by
  refine ⟨?_, ?_, ?_⟩
  any_goals exact hp
  rfl

theorem all_goals_fail (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  all_goals exact hp
