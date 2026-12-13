import Lean
-- dq case 7: a ParserDescr that a `syntax` command generated from text (the hand-over: TextEvaluationDiffers, not a door of this row)
syntax (name := userS) "zz " term:max : term
def u7 : Lean.MacroM Lean.Syntax := `(userS| zz 1)
#check (u7 : Lean.MacroM Lean.Syntax)
