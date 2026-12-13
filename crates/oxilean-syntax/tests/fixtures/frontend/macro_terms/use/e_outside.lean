open Lean in
macro "w11o " n:ident : command => `(syntax (name := $(mkIdent (n.getId.appendAfter "_x"))) "w11o" : term)
w11o baz
#check w11o
