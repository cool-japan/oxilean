import Lean
open Lean Elab Command
syntax (name := zza) "zzcmda" : command
namespace ZzN
scoped elab_rules : command | `(zzcmda) => do elabCommand (← `(notation "zznew" => 6))
end ZzN
zzcmda
example (zznew : Nat) : Nat := zznew
