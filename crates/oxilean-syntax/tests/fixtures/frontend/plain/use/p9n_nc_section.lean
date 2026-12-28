open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
syntax (name := zzq) "zzcmdq" : command
noncomputable section
@[macro zzq] def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
end
zzcmdq
example (zzmid : Nat) : Nat := zzmid
