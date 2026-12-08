theorem t1 (p q : Prop) (hp : p) (hq : q) : q ∧ (p ∧ p) := by
  constructor
  all_goals constructor

theorem t2 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  any_goals exact foo_unknown

theorem t3 (p q : Prop) (hp : p) (hq : q) : q := by
  first | exact (by exact hp) | exact hq

theorem t4 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  trivial

theorem t5 : ∀ b : Bool, b = true ∨ b = false := by
  intro b
  cases b
  · right; rfl
  · left; rfl

theorem t6 (p q r : Prop) (h : p ∨ q ∨ r) : r ∨ q ∨ p := by
  rcases h with hp | hq | hr
  · right; right; exact hp
  · right; left; exact hq
  · left; exact hr

example : ∀ p : Prop, p → p := fun _ h ↦ h
