import Lean
macro "zzmk " i:ident c:ident : command => `(inductive $i where
    | $c:ident (a : Nat))
zzmk zzI zzc
@[term_parser] def injEq : Lean.Parser.Parser := leading_parser "zzk22"
example (zzk22 : Nat) : Nat := zzk22
