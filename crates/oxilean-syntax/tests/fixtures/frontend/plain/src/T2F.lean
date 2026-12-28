module
public import Lean
open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
syntax (name := zzq) "zzcmdq" : command
public meta def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
