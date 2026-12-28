import Lean
macro "zzlr" : term => `((let rec zza (i : Nat) : Nat := i; zza 0))
macro "zzmk" : command => `(def zzf : Nat := zzlr)
zzmk
zzmk
@[term_parser] def zzq : Lean.Parser.Parser := leading_parser "zzk62"
example (zzk62 : Nat) : Nat := zzk62
