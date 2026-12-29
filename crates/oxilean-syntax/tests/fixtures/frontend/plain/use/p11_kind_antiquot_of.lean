import Lean
macro (name := Lean.Parser.Command.section.antiquot) "zzx" "zzy" "zzz" : command => `(notation "zzn4" => 0)
zzx zzy zzz
section
example (zzn4 : Nat) : Nat := 0
