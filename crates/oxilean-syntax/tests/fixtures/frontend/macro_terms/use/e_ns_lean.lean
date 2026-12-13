namespace Lean
macro "w11n " n:ident : command => `(def $(mkIdent n.getId) : Nat := 1)
end Lean
w11n termW11n
syntax "w11n" : term
#check w11n
