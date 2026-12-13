open Lean in
macro "w11mk2 " n:ident : command => `(syntax (name := $(Lean.mkIdent (`W11P2 ++ n.getId))) "w11bar" : term)
w11mk2 bar
#check w11bar
