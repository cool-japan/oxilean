-- W11 S4o entry 2: `synthInstance.maxHeartbeats` lowered before a parser definition: Lean fails to synthesize `HAndThen`
import Lean
open Lean Parser
-- control
def p0 : Parser := ident >> ident
syntax "foo0 " p0 : term
#check foo0 a b
set_option synthInstance.maxHeartbeats 1 in
def p3 : Parser := ident >> ident
syntax "foo3 " p3 : term
#check foo3 a b
