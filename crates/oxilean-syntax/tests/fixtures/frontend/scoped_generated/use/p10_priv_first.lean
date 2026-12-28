import Lean
macro "zzmk" : command => `(private def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
  @[term_parser] def zzf.match_1 : Lean.Parser.Parser := leading_parser "zzc1")
zzmk
example (zzc1 : Nat) : Nat := zzc1
