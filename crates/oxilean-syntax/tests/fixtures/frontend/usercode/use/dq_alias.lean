import Lean
-- dq case 2: `num` is no global constant here, so it resolves to the parser alias (not C)
def str2 : Lean.Parser.Parser := Lean.Parser.ident
def u2 : Lean.MacroM Lean.Syntax := `(num| 3)
#check 1
