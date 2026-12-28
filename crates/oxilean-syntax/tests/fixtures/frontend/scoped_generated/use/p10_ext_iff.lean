import Lean
macro "zzmk" : command => `(@[ext] structure zzS where
    zzx : Nat
  @[term_parser] def zzS.ext_iff : Lean.Parser.Parser := leading_parser "zzj1")
zzmk
example (zzj1 : Nat) : Nat := zzj1
