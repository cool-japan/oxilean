import Lean
open Lean Elab Command
syntax (name := zza) "zzcmda" : command
open Nat in local elab_rules : command | `(zzcmda) => do elabCommand (← `(notation "zznew" => 6))
zzcmda
example (zznew : Nat) : Nat := zznew
