import Lean
open Lean Elab
syntax (name := zzk) "zzcmdq" : command
syntax (name := zzl) "zzcmdr" : command
@[«macro».«_@».x._hyg zzk] def zzF : Macro := fun
  | `(zzcmdq) => `(syntax "zzmid1" : term)
  | _ => Macro.throwUnsupported
zzcmdq
example (zzmid1 : Nat) : Nat := zzmid1
@[macro zzl] def zzG : Macro := fun
  | `(zzcmdr) => `(syntax "zzmid2" : term)
  | _ => Macro.throwUnsupported
attribute [-«macro».«_@».x._hyg] zzG
zzcmdr
example (zzmid2 : Nat) : Nat := zzmid2
