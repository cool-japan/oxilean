import Lean
open Lean Elab
macro (name := Zz.quot) "zzq " x:term : term => `($x)
def zzuse : Nat := zzq (by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
example (zzold : Nat) : Nat := zzold
