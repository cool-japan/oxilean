-- W11 S4p entry 2 (probe handover/w11-s4p-work/probes/entry2/SvTable.lean, section E): a user `abbrev` of a class
-- unfolds under `withReducible`, so the variable is a local instance that `>>` uses (Lean: the later `syntax` fails).
-- A head of the file is not decided by the class table (the wide side for user heads): the gap stays.
import Lean
open Lean Parser
abbrev MyVarAT := AndThen Parser
section E
variable (e : MyVarAT)
def pVarUser : Parser := ident >> ident
end E
syntax "fooVarUser " pVarUser : term
#check fooVarUser abc xyz
