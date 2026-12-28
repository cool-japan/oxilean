import Lean
open Lean Elab Command
macro "both! " a:command b:command : command => `($a:command $b:command)
syntax (name := zza) "zzcmda" : command
syntax (name := zzq) "zzcmdq" : command
namespace ZzL
scoped elab_rules : command | `(zzcmdq) => pure ()
end ZzL
open Nat in both! open ZzL local elab_rules : command | `(zzcmda) => do elabCommand (← `(notation "zznew" => 6))
zzcmda
example (zznew : Nat) : Nat := zznew
