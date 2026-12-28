module
public import Lean
public meta import Lean
open Lean Elab
syntax (name := zzt) "zzterm" : term
public meta def zzF : Macro := fun
  | `(zzterm) => `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
  | _ => Macro.throwUnsupported
