theorem omega_on_prop (p : Prop) (hp : p) : p := by
  omega

theorem decide_on_prop (p : Prop) (hp : p) : p := by
  decide

theorem simp_uses_hyp (p : Prop) (hp : p) : p := by
  simp

theorem aesop_like (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  trivial

theorem omega_false (p : Prop) : p := by
  omega

theorem decide_noproof (p q : Prop) (hp : p) : q := by
  decide
