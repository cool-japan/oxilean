import Lean
open Lean Parser
-- S4l entry 2 (finding A2, probe p2): an `opaque` parser constant with `implemented_by`; Lean's
-- isParser reads its type `Parser` and evaluates it at the parse of `def c1`.
def realP : Parser := ident
@[implemented_by realP] opaque pOpaque : Parser
def c1 : MetaM Syntax := `(pOpaque| foo)
#check 1
