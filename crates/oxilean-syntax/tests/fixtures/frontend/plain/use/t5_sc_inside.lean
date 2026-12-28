import Lean
open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
syntax (name := zza) "zzcmda" : command
namespace ZzN
@[scoped macro zza] def zzF : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 0 (fun a => mkAtomFrom a "zzcmdb")) `zzb)
zzcmda
example (zzold : Nat) : Nat := zzold
end ZzN
