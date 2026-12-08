-- An unterminated raw string (round 3, S2-03).
theorem raw_before (p : Prop) (hp : p) : p := hp

def r : String := r#"abc

theorem after_raw (p : Prop) (hp : p) : p := hp
