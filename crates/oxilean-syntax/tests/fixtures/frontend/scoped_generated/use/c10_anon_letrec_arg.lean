import Lean
macro "zzin " h:ident : command => `(def zzf (k : Nat) : Nat := zzgo k
    where zzgo (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j))
macro "zzmk" : command => `(zzin zzh
  @[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzk20")
zzmk
example (zzk20 : Nat) : Nat := zzk20
