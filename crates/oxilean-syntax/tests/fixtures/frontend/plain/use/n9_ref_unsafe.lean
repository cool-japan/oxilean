open Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
syntax (name := zzq) "zzcmdq" : command
namespace ZzN
@[scoped macro zzq] private unsafe def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
open List in both! open ZzN local macro_rules | `(foo1) => `(notation "zznew" => 6)
foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
