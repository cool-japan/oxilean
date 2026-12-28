import Lean
open Lean
macro (name := zzb1) "zzcmdb1" : command => `(notation "zzmid1" => 5)
macro (name := zzb2) "zzcmdb2" : command => `(notation "zzmid2" => 5)
syntax (name := zzq) "zzcmdq" : command
section
local macro_rules
  | `(Syntax.setKind $s $_) => `(Lean.Syntax.setKind $s `zzb2)
def zzF : Macro := fun s => pure (Syntax.setKind s `zzb1)
end
