-- W11 S4v (sixth run, point 3): two parser definitions of one name, the first refused by Lean
-- for a reason the port does not read (`protected` on an atomic name at the root); Lean
-- accepts the second and `p` is "bb".
protected def p : Lean.ParserDescr := Lean.ParserDescr.symbol "aa"
def p : Lean.ParserDescr := Lean.ParserDescr.symbol "bb"
syntax "x" p : term
#check x bb
#check x aa
