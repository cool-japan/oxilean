import Lean
open Lean
macro "both!" a:command b:command : command => `($a:command $b:command)
syntax (name := zza) "zzcmda" : command
@[macro zza] def zzSetKind : Macro := fun s => pure (Syntax.setKind s `zzb)
both! syntax (name := zzb) "zzcmdb" : command zzcmda
example (zzcmdb : Nat) : Nat := zzcmdb
