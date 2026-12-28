import Lean
open Lean
open Lean.Parser.Command.InternalSyntax
macro (name := zzb) "zzcmdb" : command => `(notation "zznew" => 5)
syntax (name := zza) "zzcmda" : command
def zzSetKind : Macro := fun s => pure (Syntax.setKind s `zzb)
section
end_local_scope 1
attribute [local macro zza] zzSetKind
end
zzcmda
example (zznew : Nat) : Nat := zznew
