import Lean
macro (name := Lean.Parser.Command.check) "zzB23 " t:term : command => `(notation "zzold23" => $t)
#check 1
example (zzold23 : Nat) : Nat := zzold23
