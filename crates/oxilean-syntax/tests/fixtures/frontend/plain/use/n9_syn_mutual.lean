open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
@[macro Lean.Parser.Command.namespace] def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
mutual
def ZzM.zzd : Nat := 1
def ZzM.zze : Nat := 1
end
example (zzold : Nat) : Nat := zzold
