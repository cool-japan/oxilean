import Lean
open Lean Elab Command
section
local elab "zzcmd" : command => do elabCommand (← `(notation "zznew" => 6))
macro "mk1" : command => `(zzcmd)
end
mk1
example (zznew : Nat) : Nat := zznew
