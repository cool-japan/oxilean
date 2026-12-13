-- W11 S4n entry 5 (a) (probe probes5/ImplBy.lean): implemented_by on a parser definition: what Lean runs is not the text
import Lean
open Lean Parser
-- Entry 5 (a): `implemented_by` on a parser definition: what runs is the other constant
def pImpl2 : Parser := ident >> "zz" >> ident
@[implemented_by pImpl2] def pImpl : Parser := ident >> ident
syntax "fooM " pImpl : term
#check fooM a zz b
#check fooM a b
