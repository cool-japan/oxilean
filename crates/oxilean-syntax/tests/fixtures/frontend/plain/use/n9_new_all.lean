open Lean
macro (name := zzb1) "zzcmdb1" : command => `(notation "zzmid1" => 5)
syntax (name := zzq1) "zzcmdq1" : command
macro (name := zzb2) "zzcmdb2" : command => `(notation "zzmid2" => 5)
syntax (name := zzq2) "zzcmdq2" : command
macro (name := zzb3) "zzcmdb3" : command => `(notation "zzmid3" => 5)
syntax (name := zzq3) "zzcmdq3" : command
macro (name := zzb4) "zzcmdb4" : command => `(notation "zzmid4" => 5)
syntax (name := zzq4) "zzcmdq4" : command
noncomputable def zzF1 : Macro := fun s => pure (Syntax.setKind s `zzb1)
open Nat in attribute [local macro zzq1] zzF1
open Nat in @[local macro zzq2] noncomputable def zzF2 : Macro := fun s => pure (Syntax.setKind s `zzb2)
open List in @[local macro zzq3] protected def Nat.add : Macro := fun s => pure (Syntax.setKind s `zzb3)
open Nat in @[local macro zzq4] def zzF4 : Macro := fun s => pure (Syntax.setKind s `zzb4)
zzcmdq1
zzcmdq2
zzcmdq3
zzcmdq4
example (zzmid1 : Nat) : Nat := zzmid1
example (zzmid2 : Nat) : Nat := zzmid2
example (zzmid3 : Nat) : Nat := zzmid3
example (zzmid4 : Nat) : Nat := zzmid4
