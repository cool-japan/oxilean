import Lean
macro "zzmk" : command => `(structure zzS where
    zzx : Nat
  @[term_parser] def zzS.mk.injEq : Lean.Parser.Parser := leading_parser "zzb1")
zzmk
example (zzb1 : Nat) : Nat := zzb1
