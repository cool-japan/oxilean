import Lean
macro "zzmk" : command => `(def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
  @[term_parser] private def zzf.match_1 : Lean.Parser.Parser := leading_parser "zzc2")
zzmk
example (zzc2 : Nat) : Nat := zzc2
