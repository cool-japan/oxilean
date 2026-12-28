import Lean
open Lean Elab
syntax (name := zztk) "zzt " term : term
macro_rules
  | `(zzt `($x)) => `($x)
def zzuse : Nat := zzt `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
example (zzold : Nat) : Nat := zzold
