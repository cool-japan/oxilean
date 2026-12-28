import Lean
open Lean Elab
syntax (name := zzt) "zzterm" : term
@[macro zzt] def zzF : Macro := fun
  | `(zzterm) => `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
  | _ => Macro.throwUnsupported
def zzuse : Nat := zzterm
example (zzold : Nat) : Nat := zzold
