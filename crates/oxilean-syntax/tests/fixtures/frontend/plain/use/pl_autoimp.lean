-- W11 S4o list audit: autoImplicit false and a parser definition with an unbound α (Lean declares it with sorry; a later syntax naming its user registers)
import Lean
open Lean Parser
set_option autoImplicit false
def pA (x : α) : Parser := ident
def qA : Parser := pA 5 >> ident
syntax "fooA " qA : term
#check fooA a b
