import Lean
syntax (name := zzdup) "zzA22 " term : command
macro (name := zzdup) "zzB22 " t:term : command => `(notation "zzold22" => $t)
zzA22 1
example (zzold22 : Nat) : Nat := zzold22
