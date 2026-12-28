open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
syntax (name := zza) "zzcmda" : command
namespace ZzN
@[scoped macro zza] def zzSetKind : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
section
open ZzN
end
zzcmda
example (zzold : Nat) : Nat := zzold
