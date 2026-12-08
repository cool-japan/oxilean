theorem r1 (n : Nat) : n = n := by
  rcases n with _ | m
  · rfl
  · rfl

theorem r2 (n : Nat) (p : Prop) (hp : p) : p := by
  obtain _ | m := n
  · exact hp
  · exact hp

theorem r3 (n : Nat) : n = n := by
  match n with
  | 0 => rfl
  | m + 1 => rfl

theorem r4 (n : Nat) : n = n := by
  cases n
  · rfl
  · rfl

theorem r5 (n : Nat) : n = n := by
  induction n
  · rfl
  · rfl
