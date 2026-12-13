import Lean
-- dq6 case 2: a private parser (private names are visible to the resolution: C at u2)
private def pp2 : Lean.Parser.Parser := Lean.Parser.ident
def u2 : Lean.MacroM Lean.Syntax := `(pp2| abc)
#check 1
