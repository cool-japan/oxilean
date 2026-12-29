-- W11 S4w (part B): two declarations of one name. Lean refuses the first, a structure with a
-- field written twice, and accepts the second: `p` is the parser "bb".
structure p where
  x : Nat
  x : Nat
def p : Lean.ParserDescr := Lean.ParserDescr.symbol "bb"
syntax "x" p : term
#check x bb
#check x aa
