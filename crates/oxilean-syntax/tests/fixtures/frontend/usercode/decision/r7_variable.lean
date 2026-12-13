import Lean
open Lean Elab Term Tactic Meta
/-! A2 alone: a section variable's default elaborated again at a later command. -/
elab "atk_var" : term => do
  if (← getEnv).contains `atkMarker then Lean.Parser.addToken "tkVar" .global
  return mkConst ``Nat.zero
def tkVar := 1
section
variable (vv : Nat := atk_var)
#check tkVar
def atkMarker := 1
#check tkVar
def dVar : Nat := 0
#check tkVar
end
