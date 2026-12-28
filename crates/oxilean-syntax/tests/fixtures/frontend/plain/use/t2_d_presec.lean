open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
@[macro Lean.Parser.Command.section] def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
mutual
open Nat
def zzd : Nat := 1
def zze : Nat := 1
end
example (zzold : Nat) : Nat := zzold
