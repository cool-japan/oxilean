import Lean
open Lean Parser
-- S4l entry 2 (finding A2, probe p2): the type written `(Parser : Type)` elaborates to `.const Parser`.
def pAsc : (Parser : Type) := ident
def c3 : MetaM Syntax := `(pAsc| foo)
#check 1
