import Lean
macro "zzmk" : command => `(def zzf : Fin 2 := ⟨1, by decide⟩
  @[term_parser] def zzf._proof_1 : Lean.Parser.Parser := leading_parser "zzp1")
zzmk
example (zzp1 : Nat) : Nat := zzp1
