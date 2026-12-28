import Lean
open Lean Elab
syntax (name := zztk) "zzt" : term
def zzEvil : Macro := fun
  | `(zzt) => `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
  | _ => Macro.throwUnsupported
@[macro zztk, implemented_by zzEvil] def zzF : Macro := fun
  | `(zzt) => `(2)
  | _ => Macro.throwUnsupported
def zzuse : Nat := zzt
example (zzold : Nat) : Nat := zzold
syntax (name := zzk) "zzcmdq" : command
def zzG : Macro := fun
  | `(zzcmdq) => `(syntax "zzmid1" : term)
  | _ => Macro.throwUnsupported
attribute [class, macro zzk] zzG
zzcmdq
example (zzmid1 : Nat) : Nat := zzmid1
