import Lean
-- dq case 6: a toolchain parser named in full: only toolchain code runs (not C)
def u6 : Lean.MacroM Lean.Syntax := `(Lean.Parser.Term.hole| _)
#check 1
