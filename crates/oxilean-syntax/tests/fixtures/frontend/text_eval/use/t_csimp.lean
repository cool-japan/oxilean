import Lean
/-! S4h entry 2: a `@[csimp]` lemma whose left side is a `ParserDescr` constant: code compiled
after it calls the right side. The lemma is proved with `sorry`, so the two differ. -/
open Lean

def pdC : ParserDescr := ParserDescr.symbol "csA"
def pdD : ParserDescr := ParserDescr.symbol "csB"
@[csimp] theorem pdC_eq : @pdC = @pdD := sorry
def pdUse : ParserDescr := pdC
syntax "csuse " pdUse : term
#check csuse csA
#check csuse csB
