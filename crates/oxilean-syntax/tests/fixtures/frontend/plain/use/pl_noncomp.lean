-- W11 S4n entry 5 (a) (probe probes5/Noncomp.lean): noncomputable on a parser definition: Lean compiles no code for it
import Lean
open Lean Parser
-- Entry 5 (a): `noncomputable` on a parser definition
noncomputable def pNc : Parser := ident >> ident
syntax "fooN " pNc : term
#check fooN a b
