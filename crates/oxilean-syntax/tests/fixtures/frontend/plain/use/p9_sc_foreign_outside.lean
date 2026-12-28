open Lean
macro (name := zzb) "zzcmdb " s:str : command => `(notation "zzold" => 5)
namespace ZzN
@[scoped macro Lean.Parser.Command.print] def zzSetB : Macro := fun s => pure (Syntax.setKind s `zzb)
end ZzN
#print "f"
example (zzold : Nat) : Nat := zzold
