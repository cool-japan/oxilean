open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
@[macro Lean.Parser.Command.namespace] def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
def ZzM.zzd : Nat := 1
example (zzold : Nat) : Nat := zzold
