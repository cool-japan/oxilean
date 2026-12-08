theorem un1 (p : Prop) (hp : p) : p := hpp

theorem un2 (n : Nat) : n = n := Nat.le_refl_typo n

theorem un3 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  exact ⟨hp, hqq⟩

def un4 (n : Nat) : Nat := myHelper n

theorem un5 (p : Prop) (hp : p) : p := by
  exact hp'

theorem un6 (xs : List Nat) : xs.reverse.reverse = xs := List.reverse_reverse xs

theorem un7 (p : Prop) (h : p) : p := by
  apply hh

def un8 (n : Nat) : Nat := Nat.sux n

theorem un9 (n : Nat) : n ≤ n := Nat.le_refl n
