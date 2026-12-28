module
public import Lean
meta import Lean
open Lean
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
macro (name := zzb1) "zzcmdb1" : command => `(notation "zzmid1" => 5)
syntax (name := zzq1) "zzcmdq1" : command
macro (name := zzb2) "zzcmdb2" : command => `(notation "zzmid2" => 5)
syntax (name := zzq2) "zzcmdq2" : command
macro (name := zzb3) "zzcmdb3" : command => `(notation "zzmid3" => 5)
syntax (name := zzq3) "zzcmdq3" : command
syntax (name := zzq4) "zzcmdq4" : command
syntax (name := zzq5) "zzcmdq5" : command
@[macro zzq1] public meta def zzF1 : Macro := fun s => pure (Syntax.setKind s `zzb1)
@[macro zzq2] public meta def zzF2 : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 0 (fun x => x)) `zzb2)
@[local macro zzq3] meta def zzF3 : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 0 (fun x => x)) `zzb3)
@[macro zzq4] public meta def zzF4 : Macro := fun
  | `(zzcmdq4) => `(notation "zzmid4" => 5)
  | _ => Macro.throwUnsupported
namespace ZzN
@[scoped macro zzq5] public meta def zzF5 : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 0 (fun x => x)) `zzb1)
end ZzN
zzcmdq1
example (zzmid1 : Nat) : Nat := zzmid1
zzcmdq2
example (zzmid2 : Nat) : Nat := zzmid2
zzcmdq3
example (zzmid3 : Nat) : Nat := zzmid3
zzcmdq4
example (zzmid4 : Nat) : Nat := zzmid4
open List in both! open ZzN local macro_rules | `(foo1) => `(notation "zznew" => 6)
foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
