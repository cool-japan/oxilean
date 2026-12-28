open Lean
macro (name := zzb) "zzcmdb " s:str : command => `(notation "zzold" => 5)
macro (name := zzc) "zzcmdc " s:str : command => `(notation "zznew" => 6)
namespace ZzN
@[scoped macro Lean.Parser.Command.print] def zzSetB : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
@[macro Lean.Parser.Command.print] def zzSetC : Macro := fun s => pure (Syntax.setKind s `zzc)
open ZzN
#print "f"
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
