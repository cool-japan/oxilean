module
prelude
public import Init.Prelude
public meta import Init.Prelude
open Lean
syntax (name := zzq) "zzcmdq" many(ident) : command
public meta def zzF : Macro := fun
  | `(zzcmdq $xs*) => `(open $xs* )
  | _ => Macro.throwUnsupported
public meta def zzG : Macro := fun
  | `(zzcmdq $_*) => `(notation "zzold" => 5)
  | _ => Macro.throwUnsupported
attribute [macro zzq] zzF
zzcmdq Lean
example (zzold : Nat) : Nat := zzold
