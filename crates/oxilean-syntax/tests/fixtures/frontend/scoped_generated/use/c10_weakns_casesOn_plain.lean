import Lean
macro "zzmk " n:ident s:ident : command => `(with_weak_namespace $n structure $s where
    zzx : Nat)
zzmk zzW zzS
@[term_parser] def casesOn : Lean.Parser.Parser := leading_parser "zzk40p"
example (zzk40p : Nat) : Nat := zzk40p
