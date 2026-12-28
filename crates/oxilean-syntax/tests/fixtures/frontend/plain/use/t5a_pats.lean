import Lean
open Lean Elab
syntax (name := zztk) "zzt " term : term
syntax (name := zzsk) "zzs " term : term
@[macro zztk] def zzF : Macro := fun
  | `(zzt `($x)) => `($x)
  | _ => Macro.throwUnsupported
macro_rules
  | `(zzs `($x)) => `($x)
def zzuse : Nat := zzt `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
example (zzold : Nat) : Nat := zzold
def zzuse2 : Nat := zzs `(by_elab do Lean.Parser.addToken "zzold2" .global; return Lean.mkNatLit 1)
example (zzold2 : Nat) : Nat := zzold2
