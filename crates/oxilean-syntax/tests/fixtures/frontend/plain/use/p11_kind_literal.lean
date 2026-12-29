import Lean
macro (name := str) "zzs1" : command => `(notation "zzolds1" => 0)
zzs1
example (zzolds1 : Nat) : Nat := 0
