import Lean
open Lean Elab Command
syntax (name := zzq) "zzcmdq" : command
def zzF : Macro := fun
  | `(zzcmdq) => `(elab "zzcmdr" : command => pure ())
  | _ => Macro.throwUnsupported
attribute [local macro zzq] zzF
zzcmdq
