import Lean
section
local macro "foo1" : command => `(notation "zzold" => 5)
macro "both!" a:command b:command : command => `($a:command $b:command)
both! end foo1
example (zzold : Nat) : Nat := zzold
