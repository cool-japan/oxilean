import Lean
-- dq6 case 3: an `export` alias of a user parser (C at u3)
namespace E
def ep3 : Lean.Parser.Parser := Lean.Parser.ident
end E
export E (ep3)
def u3 : Lean.MacroM Lean.Syntax := `(ep3| abc)
#check 1
