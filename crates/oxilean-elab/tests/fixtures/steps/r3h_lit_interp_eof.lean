-- An interpolated string without its end (round 3, S2-03): Lean reads it to the end of the file.
theorem interp_before (p : Prop) (hp : p) : p := hp

def greet (n : Nat) : String := s!"hello {n}

theorem after_interp (p : Prop) (hp : p) : p := hp
