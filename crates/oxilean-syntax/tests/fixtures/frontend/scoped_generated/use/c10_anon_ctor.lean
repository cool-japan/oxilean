import Lean
macro "zzmk" : command => `(inductive zzI where
    | zzc (a : Nat))
zzmk
@[term_parser] def injEq : Lean.Parser.Parser := leading_parser "zzk4"
example (zzk4 : Nat) : Nat := zzk4
