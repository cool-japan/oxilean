-- W11 S4t (A-F1, probe P2Forms.lean): the delta deriving of a `def` (`mkInstanceNameOfType`).
def D := Nat
  deriving Repr
syntax (name := instReprD) "zzdelta" : term
#check zzdelta
