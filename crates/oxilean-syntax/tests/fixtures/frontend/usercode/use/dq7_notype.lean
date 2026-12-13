import Lean
open Lean Parser
-- S4l entry 2: a definition without a written type whose inferred type is `Parser`.
def pInf := ident
def c5 : MetaM Syntax := `(pInf| foo)
#check 1
