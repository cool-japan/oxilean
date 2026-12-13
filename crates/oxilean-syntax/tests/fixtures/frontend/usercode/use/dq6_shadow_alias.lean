import Lean
-- dq6 case 4: a user parser that shadows the parser alias `optConfig` (global names come before aliases: C at u4)
def optConfig : Lean.Parser.Parser := Lean.Parser.ident
def u4 : Lean.MacroM Lean.Syntax := `(optConfig| abc)
#check 1
