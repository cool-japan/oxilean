import Lean
macro "zzt " h:ident : term => `(let rec zzg (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j); zzg 0)
macro "zzmk " f:ident g:ident h:ident : command => `(def $f (k : Nat) : Nat := $g k
    where $g:ident (j : Nat) : Nat := zzt $h)
zzmk zzf zzgo zzh
@[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzp2"
example (zzp2 : Nat) : Nat := zzp2
