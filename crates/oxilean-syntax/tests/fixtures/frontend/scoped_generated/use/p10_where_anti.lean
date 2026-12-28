import Lean
macro "zzmk" n:ident : command => `(def $n (k : Nat) : Nat := go k
    where go (j : Nat) : Nat := j
  @[term_parser] def zzf.go : Lean.Parser.Parser := leading_parser "zzq1")
zzmk zzf
example (zzq1 : Nat) : Nat := zzq1
