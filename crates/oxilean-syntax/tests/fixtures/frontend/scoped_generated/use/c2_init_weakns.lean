import Lean
macro "zzmk " r:ident : command => `(with_weak_namespace zzW initialize $r : Nat ← pure 1)
zzmk zzr
@[term_parser] def eq_1 : Lean.Parser.Parser := leading_parser "zzn11"
example (zzn11 : Nat) : Nat := zzn11
