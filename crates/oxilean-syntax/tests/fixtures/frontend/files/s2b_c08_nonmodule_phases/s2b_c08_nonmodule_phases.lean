import Lean.Parser.Term
syntax "z1" Lean.Parser.Term.app : term
def c1 := z1 f x
syntax "z2" Lean.Parser.Level.num : term
def c2 := z2 1
syntax "z7" Lean.Parser.hexnum : term
def c7 := z7 0x1
