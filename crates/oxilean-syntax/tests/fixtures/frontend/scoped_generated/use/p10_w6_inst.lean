import Lean
macro "zzmk " h:ident : command => `(structure zzT where
    zzx : Nat
  instance : Inhabited zzT := ⟨zzgo 0⟩
    where zzgo (n : Nat) : zzT := (let rec $h:ident (i : Nat) : zzT := ⟨i⟩; $h n))
zzmk zzh
@[term_parser] def zzh : Lean.Parser.Parser := leading_parser "zzk52"
example (zzk52 : Nat) : Nat := zzk52
