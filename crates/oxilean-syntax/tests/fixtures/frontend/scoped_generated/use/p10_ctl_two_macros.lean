import Lean
macro "zzmkA" : command => `(def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2))
macro "zzmkB" : command => `(@[term_parser] def zzf.match_1 : Lean.Parser.Parser := leading_parser "zzd1")
zzmkA
zzmkB
example (zzd1 : Nat) : Nat := zzd1
