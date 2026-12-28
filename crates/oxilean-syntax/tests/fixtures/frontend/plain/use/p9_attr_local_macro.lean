open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
syntax (name := zza) "zzcmda" : command
def zzSetKind : Macro := fun s => pure (Syntax.setKind s `zzb)
open Nat in attribute [local macro zza] zzSetKind
zzcmda
example (zzold : Nat) : Nat := zzold
