import Lean
open Lean Parser
-- S4l entry 2 (finding A2, probe p2): the type written `@Parser` elaborates to `.const Parser`.
def pAt : @Parser := ident
def c2 : MetaM Syntax := `(pAt| foo)
#check 1
