import Lean
open Lean Parser
-- S4m entry 2: `variable … in` puts the variable in scope of the command after `in`
-- (`expandInCmd`: `section variable … def … end`).
variable (ident : Parser) in
def pIn : Parser := ident
syntax "fooIn " pIn : term
#check fooIn abc
