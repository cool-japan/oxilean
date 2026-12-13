import Lean
/-! S4h entry 2: `attribute [implemented_by]` given after the definition, in the same file. -/
open Lean

unsafe def pdImpl2 : ParserDescr := ParserDescr.symbol "afterB"
def pdA2 : ParserDescr := ParserDescr.symbol "afterA"
attribute [implemented_by pdImpl2] pdA2
syntax "afteruse " pdA2 : term
#check afteruse afterA
#check afteruse afterB
