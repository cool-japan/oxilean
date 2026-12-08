theorem u1 (xs : List Nat) : xs.foo = xs.foo := by
  rfl

theorem u2 (n : Nat) (h : n = n) : n = n := by
  exact Nat.bar_baz n

theorem u3 (p q : Prop) (h : p ∧ q) : q := by
  exact h.right

theorem u4 (p q : Prop) (h : p ∧ q) : q := by
  exact h.nonexistent

def u5 (xs : List Nat) : Nat := xs.length
