-- W11 S4v (finding B-F3, the second form): two definitions of one parser name; Lean refuses
-- the second, `p` keeps "aa".
def p : Lean.ParserDescr := Lean.ParserDescr.symbol "aa"
def p : Lean.ParserDescr := Lean.ParserDescr.symbol "bb"
syntax "x" p : term
#check x aa
#check x bb
