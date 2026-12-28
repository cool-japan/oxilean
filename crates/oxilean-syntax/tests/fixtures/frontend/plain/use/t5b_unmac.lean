import Lean
open Lean Elab
syntax (name := zzk) "zzcmdq" : command
@[macro zzk] def zzF : Macro := fun
  | `(zzcmdq) => `(syntax "zzmid1" : term)
  | _ => Macro.throwUnsupported
macro "zzun " f:ident : command => `(attribute [-macro] $f)
zzun zzF
zzcmdq
example (zzmid1 : Nat) : Nat := zzmid1
