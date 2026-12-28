import Lean
macro "zzmk" : command => `(structure zzP where
    zzx : Nat
  structure zzS extends zzP where
    zzy : Nat
  @[term_parser] def zzS.zzx : Lean.Parser.Parser := leading_parser "zzi1")
zzmk
example (zzi1 : Nat) : Nat := zzi1
