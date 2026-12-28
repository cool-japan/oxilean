import Lean
macro "zzmk" : command => `(def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
  @[term_parser] def zzf.eq_def : Lean.Parser.Parser := leading_parser "zzk1")
zzmk
example (zzk1 : Nat) : Nat := zzk1
