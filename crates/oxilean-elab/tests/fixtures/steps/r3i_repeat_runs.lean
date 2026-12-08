-- `repeat` runs (round 4, S2-07): where Lean shows the goals of several runs of a node, it
-- concatenates the goals of every run.

theorem rr1 (p : Prop) (hp : p) : p ∧ p ∧ p := by
  repeat (constructor; exact hp)
  exact hp

theorem rr2 (p : Prop) (hp : p) : p ∧ p := by
  repeat constructor
  exact hp
  exact hp

theorem rr3 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  all_goals first | exact hp | exact hq
