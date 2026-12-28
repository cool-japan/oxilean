open Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
syntax (name := zzq) "zzcmdq" : command
namespace Nat
@[macro zzq] def add : Macro := fun s => pure (Syntax.setKind s `zzb)
end Nat
zzcmdq
example (zzmid : Nat) : Nat := zzmid
