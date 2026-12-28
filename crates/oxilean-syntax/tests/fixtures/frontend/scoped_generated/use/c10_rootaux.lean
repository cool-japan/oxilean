import Lean
macro "zzmk" : command => `(def zzf (k : Nat) : Nat := zzgo k
    where zzgo (j : Nat) : Nat := (match j with | 0 => 1 | _ => 2)
  @[term_parser] def match_1 : Lean.Parser.Parser := leading_parser "zzk14")
zzmk
example (zzk14 : Nat) : Nat := zzk14
