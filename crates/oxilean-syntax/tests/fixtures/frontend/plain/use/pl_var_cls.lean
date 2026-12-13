-- W11 S4p entry 2 (probe handover/w11-s4p-work/probes/entry2/SvTable.lean, section C): a section variable whose type is
-- a toolchain class is a local instance; `>>` uses it, so the definition takes it as a binder and is no parser (Lean:
-- the later `syntax` fails). The class table keeps the gap.
import Lean
open Lean Parser
section C
variable (c : AndThen Parser)
def pVarCls : Parser := ident >> ident
end C
syntax "fooVarCls " pVarCls : term
#check fooVarCls abc xyz
