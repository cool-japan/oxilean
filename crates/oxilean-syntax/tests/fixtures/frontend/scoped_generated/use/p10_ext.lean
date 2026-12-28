import Lean
macro "zzmk" : command => `(@[ext] structure zzS where
    zzx : Nat
  @[term_parser] def zzS.ext : Lean.Parser.Parser := leading_parser "zzj2")
zzmk
example (zzj2 : Nat) : Nat := zzj2
