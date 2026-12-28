import Lean
macro "zzmk " f:ident g:ident h:ident : command => `(def $f (k : Nat) : Nat := $g k
    where $g:ident (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j)
  @[term_parser] def $h : Lean.Parser.Parser := leading_parser "zzk2")
zzmk zzf zzgo zzh
example (zzk2 : Nat) : Nat := zzk2
