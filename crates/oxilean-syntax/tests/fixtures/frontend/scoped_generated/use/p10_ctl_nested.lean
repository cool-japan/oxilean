import Lean
macro "zzinner" : command => `(def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2))
macro "zzouter" : command => `(zzinner
  @[term_parser] def zzf.match_1 : Lean.Parser.Parser := leading_parser "zzd3")
zzouter
example (zzd3 : Nat) : Nat := zzd3
