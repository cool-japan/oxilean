open Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
macro (name := zzc) "zzcmdc" : command => `(notation "zznew" => 6)
syntax (name := zzq) "zzcmdq" : command
open Nat
namespace ZzN
end ZzN
open ZzN
section
namespace ZzN
@[scoped macro zzq] def fa : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
end
zzcmdq
example (zzold : Nat) : Nat := zzold
example (zzmid : Nat) : Nat := zzmid
example (zznew : Nat) : Nat := zznew
