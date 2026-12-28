import Lean
open Lean Elab
syntax (name := Zz.quot) "zzq " term : term
macro_rules
  | `(zzq $x) => `($x)
def zzuse : Nat := zzq (by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
example (zzold : Nat) : Nat := zzold
