open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
namespace ZzN
@[scoped macro Lean.Parser.Command.mutual] def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
mutual
def ZzN.zzd : Nat := 1
def ZzN.zze : Nat := 1
end
example (zzold : Nat) : Nat := zzold
