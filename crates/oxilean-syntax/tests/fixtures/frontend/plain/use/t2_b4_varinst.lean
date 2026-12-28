open Lean
macro (name := zzb1) "zzcmdb1" : command => `(notation "zzmid1" => 5)
macro (name := zzb2) "zzcmdb2" : command => `(notation "zzmid2" => 5)
syntax (name := zzq1) "zzcmdq1" : command
syntax (name := zzq2) "zzcmdq2" : command
section
variable [Pure MacroM]
def zzF1 : Macro := fun s => pure (Syntax.setKind s `zzb1)
end
attribute [macro zzq1] zzF1
def zzF2 : Macro := fun s => pure (Syntax.setKind s `zzb2)
attribute [macro zzq2] zzF2
zzcmdq1
example (zzmid1 : Nat) : Nat := zzmid1
zzcmdq2
example (zzmid2 : Nat) : Nat := zzmid2
