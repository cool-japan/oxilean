import Lean
macro "zzmk " r:ident : command => `(initialize $r : Nat ← pure (let rec zzg (j : Nat) : Nat := j; zzg 0))
zzmk zzr
@[term_parser] def eq_1 : Lean.Parser.Parser := leading_parser "zzp4"
example (zzp4 : Nat) : Nat := zzp4
