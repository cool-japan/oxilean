namespace W11Sh
def mkIdent (n : Lean.Name) : Lean.Ident := Lean.mkIdent (n ++ `x)
macro "w11sh " n:ident : command => `(def $(mkIdent n.getId) : Nat := 1)
end W11Sh
w11sh termW11sh
syntax "w11sh" : term
#check w11sh
