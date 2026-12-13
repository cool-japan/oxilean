import Lean
-- dq case 5: the command's elaboration fails (unknown identifier in the signature); the evaluation happened at its parse (C at u5)
def userP5 : Lean.Parser.Parser := Lean.Parser.ident
def u5 (_x : Nope.Nope) : Lean.MacroM Lean.Syntax := `(userP5| abc)
#check 1
