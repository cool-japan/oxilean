-- W11 S4p entry 2 (probe handover/w11-s4p-work/probes/entry2/SvLocal.lean, sections B and G): `Inhabited Nat` and a
-- function type ending in `AndThen Parser` are classes for `isClass?`, so the variables are local instances; `>>`
-- does not use them (Lean registers the later `syntax`: the wide side, the gap stays).
import Lean
open Lean Parser
section B
variable (i : Inhabited Nat) (g : Nat → AndThen Parser)
def pVarInh : Parser := ident >> ident
end B
syntax "fooVarInh " pVarInh : term
#check fooVarInh abc xyz
