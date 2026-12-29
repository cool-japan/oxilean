import Lean
section
macro (name := X.antiquot_scope) "zzk80" : command => `(notation "zzold80" => 0)
zzk80
example (zzold80 : Nat) : Nat := 0
end
