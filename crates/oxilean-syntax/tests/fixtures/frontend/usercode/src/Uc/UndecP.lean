import Lean
open Lean Parser
-- Step S4l, entry 2 (finding A2): an imported parser constant the port's table lacks (an
-- `opaque` with `implemented_by`, and a definition without a written type). Nothing runs here.
def realQ : Parser := ident
@[implemented_by realQ] opaque pImpOpaque : Parser
def pImpInf := ident
