open Lean in
macro "w11d " n:ident : command => `(def $(mkIdent n.getId) : Nat := 1)
w11d termW11d
syntax "w11d" : term
#check w11d
