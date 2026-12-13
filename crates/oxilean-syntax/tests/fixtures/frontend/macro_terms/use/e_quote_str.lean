open Lean in
macro "w11qs " n:ident s:str : command => `(def $(mkIdent <| `W11S ++ n.getId) : String := $(quote "lit") ++ $s)
w11qs one "x"
syntax "w11s2" : term
#check w11s2
