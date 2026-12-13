macro "w11u " n:ident : command => `(def $(Lean.mkIdent n.getId) : Lean.Name := $(quote n.getId))
w11u termW11u
syntax "w11u" : term
#check w11u
