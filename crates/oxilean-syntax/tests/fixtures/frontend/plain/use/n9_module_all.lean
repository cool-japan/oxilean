module
public meta import Lean
public import Lean
open Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
macro (name := zzb1) "zzcmdb1" : command => `(notation "zzmid1" => 5)
syntax (name := zzq1) "zzcmdq1" : command
macro (name := zzb2) "zzcmdb2" : command => `(notation "zzmid2" => 5)
syntax (name := zzq2) "zzcmdq2" : command
macro (name := zzb3) "zzcmdb3" : command => `(notation "zzmid3" => 5)
syntax (name := zzq3) "zzcmdq3" : command
macro (name := zzb4) "zzcmdb4" : command => `(notation "zzmid4" => 5)
syntax (name := zzq4) "zzcmdq4" : command
macro (name := zzb5) "zzcmdb5" : command => `(notation "zzmid5" => 5)
syntax (name := zzq5) "zzcmdq5" : command
@[macro zzq1] def zzF1 : Macro := fun s => pure (Syntax.setKind s `zzb1)
@[macro zzq2] meta def zzF2 : Macro := fun s => pure (Syntax.setKind s `zzb2)
open Nat in @[local macro zzq3] def zzF3 : Macro := fun s => pure (Syntax.setKind s `zzb3)
@[macro zzq4] public meta def zzF4 : Macro := fun s => pure (Syntax.setKind s `zzb4)
namespace ZzN
@[scoped macro zzq5] public def zzF5 : Macro := fun s => pure (Syntax.setKind s `zzb5)
end ZzN
open List in both! open ZzN local macro_rules | `(foo1) => `(notation "zznew" => 6)
foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
zzcmdq1
zzcmdq2
zzcmdq3
zzcmdq4
example (zzmid1 : Nat) : Nat := zzmid1
example (zzmid2 : Nat) : Nat := zzmid2
example (zzmid3 : Nat) : Nat := zzmid3
example (zzmid4 : Nat) : Nat := zzmid4
