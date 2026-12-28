import Lean
macro "zzmk " t:ident g:ident h:ident : command => `(structure $t where
    zzx : Nat
  instance : Inhabited $t := ⟨$g 0⟩
    where $g:ident (n : Nat) : $t := (let rec $h:ident (i : Nat) : $t := ⟨i⟩; $h n))
zzmk zzT zzgo zzh
@[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzk53"
example (zzk53 : Nat) : Nat := zzk53
