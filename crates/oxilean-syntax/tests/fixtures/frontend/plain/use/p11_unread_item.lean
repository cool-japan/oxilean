import Lean
macro "zzme11" : command => `(def zzx11 := id (Lean.Parser.symbol "zzv11")
  syntax "zzke11 " zzx11 : term)
zzme11
example (zzke11 : Nat) : Nat := zzke11
