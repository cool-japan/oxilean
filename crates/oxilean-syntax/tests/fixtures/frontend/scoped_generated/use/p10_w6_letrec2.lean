import Lean
macro "zzmk " f:ident h:ident : command => `(def $f (k : Nat) : Nat := zzgo k
    where zzgo (j : Nat) : Nat := (let rec zzin (i : Nat) : Nat := (let rec $h:ident (m : Nat) : Nat := m; $h i); zzin j))
zzmk zzf zzh
@[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzk54"
example (zzk54 : Nat) : Nat := zzk54
