import Lean
open Lean Elab Command
namespace ZzN
scoped elab "zzcmd" : command => do elabCommand (← `(notation "zznew" => 6))
macro "mk1" : command => `(zzcmd)
end ZzN
mk1
example (zznew : Nat) : Nat := zznew
