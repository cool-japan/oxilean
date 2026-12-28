import Lean
macro "zzmk " h:ident : command => `(def zzf (k : Nat) : Nat := zzgo k
    where zzgo (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j))
zzmk zzh
@[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzk3"
example (zzk3 : Nat) : Nat := zzk3
