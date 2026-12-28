import Lean
macro "zzmk" : command => `(with_weak_namespace zzW structure zzS where
    zzx : Nat)
zzmk
@[term_parser] def casesOn : Lean.Parser.Parser := leading_parser "zzk40"
example (zzk40 : Nat) : Nat := zzk40
