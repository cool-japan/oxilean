import Lean
-- dq6 case 6: the declared type is an abbreviation of Parser: not a parser for the resolution, "unknown parser" (not C)
abbrev MyP := Lean.Parser.Parser
def ap6 : MyP := Lean.Parser.ident
def u6 : Lean.MacroM Lean.Syntax := `(ap6| abc)
#check 1
