-- A string whose text goes on over lines without its end (round 3, S2-03).
theorem ml_before (p : Prop) (hp : p) : p := hp

def s3 : String := "line one
  line two

theorem after_multi (q : Prop) (hq : q) : q := hq

example (p : Prop) (hp : p) : p := hp
