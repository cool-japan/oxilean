import Lean
macro "zzt " h:ident : term => `(let rec zzg (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j); zzg 0)
macro "zzmk " f:ident h:ident : command => `(def $f (k : Nat) : Nat := zzgo k
    where zzgo (j : Nat) : Nat := zzt $h)
zzmk zzf zzh
@[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzp1"
example (zzp1 : Nat) : Nat := zzp1
