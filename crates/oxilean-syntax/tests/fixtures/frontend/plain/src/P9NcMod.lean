import Lean
open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzmid" => 5)
syntax (name := zzq) "zzcmdq" : command
syntax (name := zzq2) "zzcmdq2" : command
@[macro zzq] noncomputable def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
noncomputable def zzG : Macro := fun s => pure (Syntax.setKind s `zzb)
