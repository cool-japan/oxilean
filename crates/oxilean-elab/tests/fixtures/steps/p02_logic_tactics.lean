theorem t_assumption_none (p q : Prop) (hp : p) : q := by
  assumption

theorem t_contradiction_none (p : Prop) (hp : p) : p ∧ p := by
  contradiction

theorem t_simp_and (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  simp [hp, hq]

theorem t_simp_only_none (p : Prop) (hp : p) : p := by
  simp only []

theorem t_exfalso_then_exact (p : Prop) (hp : p) : p := by
  exfalso
  exact hp

theorem t_norm_num (p : Prop) (hp : p) : p := by
  norm_num

theorem t_linarith (p : Prop) (hp : p) : p := by
  linarith

theorem t_trivial_and (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  trivial

theorem t_simp_all (p : Prop) (hp : p) : p := by
  simp_all

theorem t_rfl_iff (p : Prop) : p ↔ p := by
  rfl

theorem t_exact_wrong (p q : Prop) (hp : p) : q := by
  exact hp

theorem t_apply_and (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  apply And.intro hp hq

theorem t_constructor_iff (p : Prop) : p ↔ p := by
  constructor
  · intro h; exact h
  · intro h; exact h

theorem t_intro_extra (p : Prop) (hp : p) : p := by
  intro h
