import Lean
macro (name := X.antiquot) "zzk05" : command => `(notation "zzold5" => 0)
zzk05
example (zzold5 : Nat) : Nat := zzold5
