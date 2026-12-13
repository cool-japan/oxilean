import Lean
-- dq6 case 7: a hand-written ParserDescr naming another user parser through `.parser` (C at u7)
def inner7 : Lean.Parser.Parser := Lean.Parser.ident
def d7 : Lean.ParserDescr := Lean.ParserDescr.parser ``inner7
def u7 : Lean.MacroM Lean.Syntax := `(d7| abc)
#check 1
