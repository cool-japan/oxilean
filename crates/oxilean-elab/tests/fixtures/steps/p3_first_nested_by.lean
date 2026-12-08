theorem t3 (p q : Prop) (hp : p) (hq : q) : q := by
  first | exact (by exact hp) | exact hq
