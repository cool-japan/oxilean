import Lean
macro "zzt " h:ident : term => `(let rec zzg (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j); zzg 0)
macro "zzmk " r:ident h:ident : command => `(initialize $r : Nat ← pure (let rec zzgo (j : Nat) : Nat := zzt $h; zzgo 0))
zzmk zzr zzh
@[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzp7"
example (zzp7 : Nat) : Nat := zzp7
