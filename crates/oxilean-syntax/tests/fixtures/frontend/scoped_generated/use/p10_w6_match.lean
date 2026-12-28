import Lean
macro "zzmk" : command => `(def zzf (k : Nat) : Nat := (match k with | 0 => 1 | _ => 2)
  @[term_parser] def match_1 : Lean.Parser.Parser := leading_parser "zzk51")
zzmk
example (zzk51 : Nat) : Nat := zzk51
