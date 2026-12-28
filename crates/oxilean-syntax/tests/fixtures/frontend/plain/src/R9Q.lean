open Lean
syntax (name := zzq) "zzcmdq" : command
macro (name := zzbq) "zzcmdbq" : command => `(notation "zzold" => 5)
namespace ZzN
@[scoped macro zzq] def zzSetBQ : Macro := fun s => pure (Syntax.setKind s `zzbq)
end ZzN
