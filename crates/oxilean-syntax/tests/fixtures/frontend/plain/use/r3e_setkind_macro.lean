import Lean
open Lean
macro "both!" a:command b:command : command => `($a:command $b:command)
syntax (name := zza) "zzcmda" : command
@[macro zza] def zzSetKind : Macro := fun s => pure (Syntax.setKind s `zzb)
both! macro (name := zzb) "zzcmdb" : command => `(notation "zznew" => 6) zzcmda
example (zznew : Nat) : Nat := zznew
