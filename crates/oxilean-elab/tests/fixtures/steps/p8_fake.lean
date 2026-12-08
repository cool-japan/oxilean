theorem f1 (p q : Prop) (hp : p) : q := by
  simp

theorem f2 (p q : Prop) (hp : p) : q := by
  decide

theorem f3 (p q : Prop) (hp : p) : q := by
  omega

theorem f4 (p q : Prop) (hp : p) : q := by
  tauto

theorem f5 (p q : Prop) (hp : p) : q := by
  aesop

theorem f6 (p q : Prop) (hp : p) : q := by
  contradiction

theorem f7 (p q : Prop) (hp : p) : q := by
  exact?

theorem f8 (p q : Prop) (hp : p) : q := by
  simp_all

theorem f9 (p q : Prop) (hp : p) : q := by
  norm_num

theorem f10 (p q : Prop) (hp : p) : q := by
  linarith
