import Lean
-- dq case 1 (door round six, audit-cost/dq.lean): the name is a syntax category; Lean parses with the category and evaluates nothing, although a parser constant of the same name exists (not C)
def catp : Lean.Parser.Parser := Lean.Parser.ident
declare_syntax_cat catp
syntax ident : catp
def u1 : Lean.MacroM Lean.Syntax := `(catp| abc)
#check 1
