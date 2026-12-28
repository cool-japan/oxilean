import Lean
macro "zzmk" : command => `(def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2))
zzmk
@[term_parser] def zzf.match_1 : Lean.Parser.Parser := leading_parser "zzd5"
example (zzd5 : Nat) : Nat := zzd5
