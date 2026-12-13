import Lean
-- dq6 case 5: a declaration that is no parser at a nearer namespace level hides the root parser: Lean's "unknown parser", nothing evaluated (not C)
def nsP5 : Lean.Parser.Parser := Lean.Parser.ident
namespace N
def nsP5 : Nat := 0
def u5 : Lean.MacroM Lean.Syntax := `(nsP5| abc)
end N
#check 1
