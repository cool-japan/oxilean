open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
syntax (name := zza) "zzcmda" : command
macro_rules | `(zzcmda) => `(notation "zznew" => 6)
section
@[local macro zza] def zzSetKind : Macro := fun s => pure (Syntax.setKind s `zzb)
end
zzcmda
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
