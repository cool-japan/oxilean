open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
namespace ZzN
@[scoped macro Lean.Parser.Command.section] def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
open Nat in notation "zznew" => 6
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
