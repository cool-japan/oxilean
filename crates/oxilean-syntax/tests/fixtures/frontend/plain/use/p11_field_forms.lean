import Lean
macro "zzmk " s:ident : command => `(class $s where
    (zzx zzy : Nat)
    {zzi : Nat}
    [zzj : Inhabited Nat])
zzmk zzS
@[term_parser] def zzS.zzy : Lean.Parser.Parser := leading_parser "zzk62"
example (zzk62 : Nat) : Nat := zzk62
@[term_parser] def zzS.zzi : Lean.Parser.Parser := leading_parser "zzk63"
example (zzk63 : Nat) : Nat := zzk63
@[term_parser] def zzS.zzj : Lean.Parser.Parser := leading_parser "zzk64"
example (zzk64 : Nat) : Nat := zzk64
macro "zzct " s:ident : command => `(structure $s where
    zzmake ::
    zzx : Nat)
zzct zzT
@[term_parser] def zzT.zzmake : Lean.Parser.Parser := leading_parser "zzk65"
example (zzk65 : Nat) : Nat := 0
