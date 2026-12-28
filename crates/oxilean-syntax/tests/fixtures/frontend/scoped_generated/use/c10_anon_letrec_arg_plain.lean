import Lean
macro "zzin " f:ident g:ident h:ident : command => `(def $f (k : Nat) : Nat := $g k
    where $g:ident (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j))
macro "zzmk " f:ident g:ident h:ident : command => `(zzin $f $g $h
  @[term_parser] def $h : Lean.Parser.Parser := leading_parser "zzk21")
zzmk zzf zzgo zzh
example (zzk21 : Nat) : Nat := zzk21
