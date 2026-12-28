import Lean
macro "zzt " h:ident : term => `(let rec zzg (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j); zzg 0)
macro "zzmk " h:ident : command => `(initialize zzr : Nat ← pure (zzt $h))
zzmk zzh
@[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzn9"
example (zzn9 : Nat) : Nat := zzn9
