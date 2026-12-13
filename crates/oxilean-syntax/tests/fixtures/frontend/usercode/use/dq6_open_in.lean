import Lean
-- dq6 case 1 (check6/probes/dq6.lean): `open A B in` with A.p1 a parser and B.p1 a Nat: the type filter leaves one parser (C at u1)
namespace A
def p1 : Lean.Parser.Parser := Lean.Parser.ident
end A
namespace B
def p1 : Nat := 0
end B
open A B in
def u1 : Lean.MacroM Lean.Syntax := `(p1| abc)
#check 1
