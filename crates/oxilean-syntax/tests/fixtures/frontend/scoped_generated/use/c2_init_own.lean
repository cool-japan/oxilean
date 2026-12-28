import Lean
macro "zzmk" : command => `(initialize zzr : Nat ← pure (let rec zzg (j : Nat) : Nat := j; zzg 0))
zzmk
@[term_parser] def eq_1 : Lean.Parser.Parser := leading_parser "zzn10"
example (zzn10 : Nat) : Nat := zzn10
