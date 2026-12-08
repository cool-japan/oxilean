-- An unterminated string inside a tactic block (round 3, S2-03).
theorem t_str (p : Prop) (hp : p) : p := by
  have s : String := "oops
  exact hp

theorem after_tactic_string (p : Prop) (hp : p) : p := hp
