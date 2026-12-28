open Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
syntax (name := zzq) "zzcmdq" : command
@[macro zzq] noncomputable def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
zzcmdq
example (zzmid : Nat) : Nat := zzmid
