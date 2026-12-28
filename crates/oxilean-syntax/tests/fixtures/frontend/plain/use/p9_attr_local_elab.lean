import Lean
open Lean Elab Command
syntax (name := zza) "zzcmda" : command
def zzEl : CommandElab := fun _ => do elabCommand (← `(notation "zznew" => 6))
open Nat in attribute [local command_elab zza] zzEl
zzcmda
example (zznew : Nat) : Nat := zznew
