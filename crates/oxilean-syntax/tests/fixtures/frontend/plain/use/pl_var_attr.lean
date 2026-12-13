-- W11 S4p entry 2 (probe handover/w11-s4p-work/probes/entry2/SvLocal.lean, section I): `attribute [class]` given by
-- hand makes a toolchain inductive type a class (`addClass`, Lean/Class.lean:167-178; Mathlib does it for
-- `WellFounded`), and the variables of that type local instances at every later command. After an `attribute
-- [class]` of the file the class table shows no toolchain head no class (the wide side): the gap; Lean registers
-- (the local instance is not used by `>>`).
import Lean
open Lean Parser
attribute [class] Nat
section I
variable (n : Nat)
def pVarAttr : Parser := ident >> ident
end I
syntax "fooVarAttr " pVarAttr : term
#check fooVarAttr abc xyz
