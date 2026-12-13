-- W11 S4p entry 2 (probe handover/w11-s4p-work/probes/entry2/SvTable.lean, section D): `outParam` is a reducible
-- toolchain definition whose unfolding has a variable head; `isClassExpensive?` unfolds it to the class, so the
-- variable is a local instance that `>>` uses (Lean: the later `syntax` fails). The class table keeps the gap.
import Lean
open Lean Parser
section D
variable (d : outParam (AndThen Parser))
def pVarOutp : Parser := ident >> ident
end D
syntax "fooVarOutp " pVarOutp : term
#check fooVarOutp abc xyz
