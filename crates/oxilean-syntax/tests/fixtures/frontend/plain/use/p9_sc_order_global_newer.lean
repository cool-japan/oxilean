open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
macro (name := zzc) "zzcmdc" : command => `(notation "zznew" => 6)
syntax (name := zza) "zzcmda" : command
namespace ZzN
@[scoped macro zza] def zzSetB : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
open ZzN
@[macro zza] def zzSetC : Macro := fun s => pure (Syntax.setKind s `zzc)
zzcmda
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
