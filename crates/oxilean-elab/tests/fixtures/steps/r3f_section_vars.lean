section
variable (p q r : Prop)

example (hp : p) : p := by
  exact hp

theorem t1 (hp : p) : p := by
  exact hp

def d1 (hp : p) : p := by
  exact hp

example : True := by
  trivial

theorem t2 (hq : q) : q ∨ r := by
  exact Or.inl hq
end
