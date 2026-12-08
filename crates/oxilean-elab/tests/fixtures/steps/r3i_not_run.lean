-- After a step OxiLean does not run, or a step that fails, no goals are shown: its After and the
-- later steps of its sequence are "not run" (round 4, S2-04). Lean's own answer after a failed
-- tactic: the goals before it (error recovery).

theorem nr_unsupported (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  simp
  exact hq

theorem nr_failed (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  exact hq
  exact hq

theorem nr_bullet (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · omega
  · exact hq

theorem nr_try (p : Prop) (hp : p) : p := by
  try simp
  exact hp

theorem nr_nested (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  have h : p := by
    simp
    exact hp
  exact ⟨h, hq⟩

theorem nr_case (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  case left =>
    exact hq
    exact hp
  case right => exact hq
