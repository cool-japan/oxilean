import Lean
open Lean Parser
-- S4l entry 2 (probe p2's control): a name nothing declares is Lean's "unknown parser"; a
-- declaration typed `Nat` of the same file is no candidate parser.
def pNat : Nat := 0
def c4 : MetaM Syntax := `(pNope| foo)
def c6 : MetaM Syntax := `(pNat| foo)
#check 1
