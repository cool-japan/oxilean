-- A tactic that runs several times (`all_goals`, `<;>`, `any_goals`, `repeat`, `first`) where one
-- run fails beside runs that closed their goals: the goals at the failed run are not known.
theorem fr1 (p q r : Prop) (hp : p) (hr : r) : p ∧ q ∧ r := by
  refine ⟨?_, ?_, ?_⟩
  all_goals exact hp

theorem fr2 (p q : Prop) (hp : p) : p ∧ q := by
  constructor <;> exact hp

theorem fr3 (p q : Prop) (hp : p) (hq : q) : p ∧ (q ∧ p) := by
  repeat (constructor; exact hp)
  exact hq

theorem fr4 (p q : Prop) (hp : p) (hq : q) : (q ∧ p) ∧ (p ∧ q) := by
  constructor
  any_goals exact hp

theorem fr5 (p q r : Prop) (hq : q) (hr : r) : p := by
  first | exact hq | exact hr

theorem fr6 (p q : Prop) (hq : q) : (p → q) ∧ q := by
  constructor
  all_goals intro h
  all_goals exact hq

theorem fr7 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  any_goals exact hp
  exact hq

theorem fr8 (a b c : Prop) (ha : a) (hc : c) : a ∧ b ∧ c := by
  refine ⟨?_, ?_, ?_⟩ <;> assumption
