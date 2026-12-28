import Lean
macro "zzmk" : command => `(structure zzS where
    zzc ::
    zzx : Nat)
zzmk
@[term_parser] def injEq : Lean.Parser.Parser := leading_parser "zzk5"
example (zzk5 : Nat) : Nat := zzk5
