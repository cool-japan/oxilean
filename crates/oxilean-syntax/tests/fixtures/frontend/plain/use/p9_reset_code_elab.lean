import Lean
open Lean Elab Command
macro "both! " a:command b:command : command => `($a:command $b:command)
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
syntax (name := zza) "zzcmda" : command
syntax (name := zzq) "zzcmdq" : command
namespace ZzN
@[scoped macro zzq] def zzSetKind : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
open Nat in both! open ZzN local elab_rules : command | `(zzcmda) => do elabCommand (← `(notation "zznew" => 6))
zzcmda
example (zznew : Nat) : Nat := zznew
