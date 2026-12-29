import Lean
-- a64_syn_open
section
namespace A0
syntax zzitem := "zzin"
end A0
section
open A0
macro "zzdefb" : command => `(syntax "zzk64" zzitem : term)
end
zzdefb
example (zzk64 : Nat) : Nat := 0
end
-- a28_field_hand
section
macro "zzmk28 " s:ident f:ident : command => `(structure $s where
  $f:ident : Nat)
macro "zzm28 " s:ident : command => `(zzmk28 $s zzf)
zzm28 zzS29
@[term_parser] def zzS29.zzf : Lean.Parser.Parser := leading_parser "zzk29"
example (zzk29 : Nat) : Nat := zzk29
end
-- a32_ctor_field
section
macro "zzm35 " s:ident : command => `(structure $s where
  zzc :: 
  zzc : Nat)
zzm35 zzS35
@[term_parser] def zzS35.zzc : Lean.Parser.Parser := leading_parser "zzk35"
example (zzk35 : Nat) : Nat := zzk35
end
-- literal kinds
macro (name := str) "zzs1" : command => `(notation "zzolds1" => 0)
zzs1
example (zzolds1 : Nat) : Nat := 0
macro (name := num) "zzs2 " "zzs2b" : command => `(notation "zzolds2" => 0)
zzs2 zzs2b
example (zzolds2 : Nat) : Nat := 0
macro (name := name) "zzs3" : command => `(notation "zzolds3" => 0)
zzs3
example (zzolds3 : Nat) : Nat := 0
