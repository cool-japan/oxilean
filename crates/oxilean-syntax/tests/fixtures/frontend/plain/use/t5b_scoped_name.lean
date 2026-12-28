import Lean
open Lean Elab
syntax (name := zzk) "zzcmdq" : command
def zzF : Macro := fun
  | `(zzcmdq) => `(syntax "zzmid1" : term)
  | _ => Macro.throwUnsupported
def zzG : Macro := fun _ => do
  let r ← `(syntax "zzmid2" : term)
  return r
attribute [«macro».«_@».x._hyg zzk] zzF
zzcmdq
example (zzmid1 : Nat) : Nat := zzmid1
attribute [«macro».«_@».x._hyg zzk] zzG
zzcmdq
example (zzmid2 : Nat) : Nat := zzmid2
