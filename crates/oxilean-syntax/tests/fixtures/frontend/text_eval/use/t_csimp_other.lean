import Lean
/-! S4h entry 2: a `@[csimp]` lemma whose left side is a constant the evaluated description
never names: the description's text value is what Lean's compiled code computes. -/
open Lean

def slowId (n : Nat) : Nat := n
def fastId (n : Nat) : Nat := n
@[csimp] theorem slowId_eq : @slowId = @fastId := rfl
def pdO : ParserDescr := ParserDescr.symbol "otA"
syntax "otuse " pdO : term
#check otuse otA
