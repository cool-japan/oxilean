import Lean
open Lean Elab Command
macro "both! " a:command b:command : command => `($a:command $b:command)
syntax (name := zza) "zzcmda" : command
syntax (name := zzq) "zzcmdq" : command
namespace ZzN
scoped macro_rules | `(zzcmdq) => `(def zzq1 := 1)
end ZzN
open Nat in both! open ZzN local elab_rules : command | `(zzcmda) => do elabCommand (← `(notation "zznew" => 6))
zzcmda
example (zznew : Nat) : Nat := zznew
