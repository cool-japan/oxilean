open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
syntax (name := zza) "zzcmda" : command
@[local macro zza] def ZzM.ZzK.zzSetKind : Macro := fun s => pure (Syntax.setKind s `zzb)
zzcmda
example (zzold : Nat) : Nat := zzold
