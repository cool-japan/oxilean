-- W11 S4n (finding C5): an instance-implicit section variable that `>>` uses; a `syntax` names
-- the constant (Lean: `pInst2 [inst : AndThen Parser] : Parser`, so "unknown parser").
import Lean
open Lean Parser
section I
variable (α : Type) [inst : AndThen Parser]
def pInst2 : Parser := ident >> ident
end I
#check pInst2
syntax "fooInst2 " pInst2 : term
#check fooInst2 abc xyz
