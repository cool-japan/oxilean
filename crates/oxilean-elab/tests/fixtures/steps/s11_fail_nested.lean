-- A failure inside a bullet, a nested `have … := by` and a `case`: the enclosing block carries on.

theorem fail_in_bullet (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor
  · exact hq
  · exact hq

theorem fail_in_have (p q : Prop) (hp : p) (hq : q) : q ∧ p := by
  have hq' : q := by
    exact hp
  exact ⟨hq', hp⟩

theorem fail_in_case (n : Nat) : n = n ∧ 0 = 1 := by
  constructor
  case left => rfl
  case right => rfl
