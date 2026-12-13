import Uc.UndecP
open Lean Parser
-- S4l entry 2: a dynamic quotation naming an imported constant the port cannot class.
def c8 : MetaM Syntax := `(pImpOpaque| foo)
def c9 : MetaM Syntax := `(pImpInf| foo)
#check 1
