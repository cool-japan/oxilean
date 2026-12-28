import Lean
def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
macro "zzmk" : command => `(@[term_parser] def zzf.match_1 : Lean.Parser.Parser := leading_parser "zzd4")
zzmk
example (zzd4 : Nat) : Nat := zzd4
