import Lean
-- dq6 case 8: a user TrailingParser (C at u8)
def tp8 : Lean.Parser.TrailingParser := Lean.Parser.ident
def u8 : Lean.MacroM Lean.Syntax := `(tp8| abc)
#check 1
