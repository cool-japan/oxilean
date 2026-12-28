import Lean
macro "zzmk" : command => `(structure zzS where
    zzx : Nat
  @[term_parser] def zzS.rec : Lean.Parser.Parser := leading_parser "zzb2")
zzmk
example (zzb2 : Nat) : Nat := zzb2
