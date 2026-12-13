import Lean
-- dq case 3: a plain user `Parser` that nothing registered; Lean evaluates it while it parses `def u3` (C at u3)
def userP : Lean.Parser.Parser := Lean.Parser.ident
def u3 : Lean.MacroM Lean.Syntax := `(userP| abc)
#check 1
