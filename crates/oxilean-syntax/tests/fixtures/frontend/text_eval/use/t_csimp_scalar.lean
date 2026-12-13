import Lean
/-! S4h entry 2: a `@[csimp]` lemma whose left side is a `String` constant a description reads:
the description's code, compiled after the lemma, reads the right side. -/
open Lean

def symA : String := "scA"
def symB : String := "scB"
@[csimp] theorem symA_eq : @symA = @symB := sorry
def pdS : ParserDescr := ParserDescr.symbol symA
syntax "scuse " pdS : term
#check scuse scA
#check scuse scB
