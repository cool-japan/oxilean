-- W11 S4n (channel I, the narrowing the text shows): variables whose types are universes or
-- headed by an earlier variable are no local instances; a definition that does not name them
-- is a parser constant.
import Lean
open Lean Parser
section S
variable (α : Type) (β : Sort 2) (f : α → β) {γ : Type → Prop}
def pSorts : Parser := ident >> ident
end S
#check pSorts
syntax "fooSorts " pSorts : term
#check fooSorts abc xyz
