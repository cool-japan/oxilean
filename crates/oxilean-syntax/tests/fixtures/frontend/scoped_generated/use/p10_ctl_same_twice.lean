import Lean
macro "zzmk" : command => `(def zzf : Nat := 1
  @[term_parser] def zzf.zzaux : Lean.Parser.Parser := leading_parser "zzd2")
zzmk
zzmk
example (zzd2 : Nat) : Nat := zzd2
