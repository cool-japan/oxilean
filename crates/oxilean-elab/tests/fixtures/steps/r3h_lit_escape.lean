-- Bad escapes (round 3, S2-03): Lean reports the escape character and reads on; the closing
-- quote of the string then opens a string that runs to the end of the file, reported at it.
theorem esc_before (p : Prop) (hp : p) : p := hp

def s : String := "a\qb"

theorem after_escape (p : Prop) (hp : p) : p := hp

def c2 : Char := '\q'

theorem after_char_escape (p : Prop) (hp : p) : p := hp
