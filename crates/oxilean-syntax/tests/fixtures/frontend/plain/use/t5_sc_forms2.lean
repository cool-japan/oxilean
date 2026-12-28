import Lean
open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
syntax (name := zza) "zzcmda" : command
namespace ZzN
@[scoped macro zza] def zzSetKind : Macro := fun s => pure (Syntax.setKind (Syntax.modifyArg s 0 (fun a => mkAtomFrom a "zzcmdb")) `zzb)
def zzother := 1
end ZzN
open ZzN (zzSetKind)
zzcmda
open ZzN renaming zzSetKind → zzSK
zzcmda
example (zzold : Nat) : Nat := zzold
open ZzN hiding zzother
zzcmda
example (zzold : Nat) : Nat := zzold
