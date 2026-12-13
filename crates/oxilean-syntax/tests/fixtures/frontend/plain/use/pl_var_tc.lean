-- W11 S4p entry 2 (channel I with the class table; probe handover/w11-s4p-work/probes/entry2/SvLocal.lean, sections A and H):
-- section variables whose types are headed by toolchain constants that are no class (an inductive type, a structure,
-- a definition that is not reducible, a function type ending in one) are no local instances; a definition that does
-- not name them is a parser constant, a `syntax` under them registers.
import Lean
open Lean Parser
section A
variable (n : Nat) (s : String) (xs : List Nat) (t : TSyntax `term) (pt : Lean.PrefixTree Nat Nat compare) (g : Nat → String)
def pVarTc : Parser := ident >> ident
syntax "fooVarIn" : term
end A
#check pVarTc
syntax "fooVarTc " pVarTc : term
#check fooVarTc abc xyz
#check fooVarIn
