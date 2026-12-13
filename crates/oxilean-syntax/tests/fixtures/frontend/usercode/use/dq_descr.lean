import Lean
-- dq case 4 without the detector: a written `ParserDescr` the port evaluates from the text (audit-cost/REPORT.md (d): TextEvaluationDiffers, not C)
def userD : Lean.ParserDescr := Lean.ParserDescr.const `ident
def u4 : Lean.MacroM Lean.Syntax := `(userD| abc)
#check 1
