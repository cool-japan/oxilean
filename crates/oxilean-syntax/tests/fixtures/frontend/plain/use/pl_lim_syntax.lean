-- W11 S4o entry 2: `maxHeartbeats` lowered by `set_option … in` before a `syntax`: Lean does not register it
import Lean
open Lean Parser
-- control
def p0 : Parser := ident >> ident
syntax "foo0 " p0 : term
#check foo0 a b
set_option maxHeartbeats 1 in
syntax "foo6 " p0 : term
#check foo6 a b
