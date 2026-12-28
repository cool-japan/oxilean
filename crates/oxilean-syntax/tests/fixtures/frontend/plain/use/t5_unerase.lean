import Lean
open Lean Elab
syntax (name := zzl) "zzcmdr" : command
@[macro zzl] def zzG : Macro := fun
  | `(zzcmdr) => `(syntax "zzmid2" : term)
  | _ => Macro.throwUnsupported
attribute [-«macro».«_@».x._hyg] zzG
zzcmdr
example (zzmid2 : Nat) : Nat := zzmid2
