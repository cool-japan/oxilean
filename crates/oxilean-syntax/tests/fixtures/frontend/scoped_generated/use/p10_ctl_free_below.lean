import Lean
macro "zzmk" : command => `(def zzf (n : Nat) : Nat := (match n with | 0 => 1 | _ => 2)
  @[term_parser] def zzf.zzfree : Lean.Parser.Parser := leading_parser "zzh1")
zzmk
example (zzh1 : Nat) : Nat := zzh1
