import Lean
open Lean Elab
syntax (name := zzk) "zzcmdq" : command
def zzF : Macro := fun
  | `(zzcmdq) => `(syntax "zzmid1" : term)
  | _ => Macro.throwUnsupported
attribute [«macro».«_@».x._hyg zzk] zzF
zzcmdq
example (zzmid1 : Nat) : Nat := zzmid1
